//! Setup wizard backend.
//!
//! Finds or installs Scoop and the Twitch CLI, saves the Twitch app's Client ID and
//! Secret, and logs in. Every program runs hidden (CREATE_NO_WINDOW); its output is
//! streamed to the wizard's "Details" panel and the log file instead.
//!
//! With `simulate_setup=true` in config.ini every step still runs its real checks
//! (PowerShell, admin rights, execution policy, network, Git, credential check,
//! a real browser login), but nothing on the PC is changed: installs are skipped and
//! the Twitch CLI is pointed at a throwaway config file in a sandbox folder.

use crate::config;
use crate::twitch::{hidden_command, AppError, TwitchCli, TwitchUser};
use crate::AppState;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// Permission the app needs to change your category and stream info.
pub const SCOPE: &str = "channel:manage:broadcast";
const SCOOP_INSTALL_URL: &str = "https://get.scoop.sh";
const BUCKET_URL: &str = "https://github.com/twitchdev/scoop-bucket.git";
const MANIFEST_URL: &str = "https://raw.githubusercontent.com/twitchdev/scoop-bucket/main/twitch-cli.json";
/// The Twitch CLI's login server listens here; it must match the app's OAuth Redirect URL.
const LOGIN_PORT: u16 = 3000;

const INSTALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const LOGIN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const SHORT_TIMEOUT: Duration = Duration::from_secs(60);

/// Wizard state kept between steps.
#[derive(Default)]
pub struct SetupState {
    /// Set by the Cancel button; the running process is killed.
    cancel: AtomicBool,
}

#[derive(Serialize, Clone)]
struct LogLine {
    step: String,
    line: String,
}

/// Result of a wizard step.
#[derive(Serialize)]
pub struct StepDone {
    pub message: String,
    pub path: Option<String>,
    pub simulated: bool,
}

#[derive(Serialize)]
pub struct SetupStatus {
    pub simulate: bool,
    /// Open the wizard on start?
    pub needs_setup: bool,
    /// "missing" (no Twitch CLI), "incomplete" (CLI found, not set up), "ok"
    pub reason: &'static str,
    pub scoop_path: Option<String>,
    pub git_path: Option<String>,
    pub cli_path: Option<String>,
    pub cli_version: Option<String>,
    pub configured: bool,
    pub client_id_hint: Option<String>,
    pub logged_in: bool,
    pub has_scope: bool,
    pub cli_config_path: Option<String>,
    pub login_port: u16,
    pub scope: &'static str,
}

// ---------------------------------------------------------------- helpers

fn emit(app: &AppHandle, step: &str, line: &str) {
    let line = sanitize(line);
    if line.trim().is_empty() {
        return;
    }
    log_info!("[setup:{step}] {line}");
    let _ = app.emit("setup-log", LogLine { step: step.to_string(), line });
}

/// Removes colour codes and hides tokens/secrets the CLI prints.
fn sanitize(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // skip ESC [ ... letter
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(n) = chars.next() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if c != '\r' {
            out.push(c);
        }
    }
    let lower = out.to_ascii_lowercase();
    for key in ["access token:", "refresh token:", "user access token:", "app access token:", "client secret:"] {
        if let Some(i) = lower.find(key) {
            return format!("{} (hidden)", &out[..i + key.len()]);
        }
    }
    out
}

fn powershell_exe() -> String {
    if let Ok(root) = std::env::var("SystemRoot") {
        let p = PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        if p.is_file() {
            return p.display().to_string();
        }
    }
    "powershell".into()
}

/// PowerShell's -EncodedCommand wants base64 of UTF-16LE. Avoids every quoting problem.
fn encode_ps(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

fn ps_args(script: &str) -> Vec<String> {
    let full = format!(
        "$ProgressPreference='SilentlyContinue'\n[Console]::OutputEncoding=[Text.Encoding]::UTF8\n\
         [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12\n{script}"
    );
    vec![
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-ExecutionPolicy".into(),
        "Bypass".into(),
        "-EncodedCommand".into(),
        encode_ps(&full),
    ]
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

struct Outcome {
    success: bool,
    output: String,
}

/// Runs a program hidden, streaming each output line to the wizard.
/// `shown` is what the Details panel shows as the command (so secrets stay out of it).
fn run_streaming(
    app: &AppHandle,
    setup: &SetupState,
    step: &str,
    program: &str,
    args: &[String],
    shown: &str,
    timeout: Duration,
) -> Result<Outcome, AppError> {
    emit(app, step, &format!("> {shown}"));
    setup.cancel.store(false, Ordering::SeqCst);
    let mut cmd = hidden_command(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| {
        log_error!("Could not start {program}: {e}");
        AppError::setup(format!("Could not start {program}: {e}"))
    })?;

    let collected = Arc::new(Mutex::new(String::new()));
    let mut readers = Vec::new();
    let pipes: Vec<Box<dyn Read + Send>> = vec![
        Box::new(child.stdout.take().unwrap()),
        Box::new(child.stderr.take().unwrap()),
    ];
    for pipe in pipes {
        let app = app.clone();
        let step = step.to_string();
        let collected = collected.clone();
        readers.push(std::thread::spawn(move || {
            let mut reader = BufReader::new(pipe);
            let mut buf = Vec::new();
            while reader.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
                let line = String::from_utf8_lossy(&buf).trim_end().to_string();
                buf.clear();
                emit(&app, &step, &line);
                let mut c = collected.lock().unwrap();
                c.push_str(&line);
                c.push('\n');
            }
        }));
    }

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if setup.cancel.load(Ordering::SeqCst) {
                    let _ = child.kill();
                    let _ = child.wait();
                    emit(app, step, "Cancelled.");
                    return Err(AppError { kind: "cancelled", message: "Cancelled".into() });
                }
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    emit(app, step, "Timed out.");
                    return Err(AppError::api(format!("Timed out after {} minutes", timeout.as_secs() / 60)));
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(e) => return Err(AppError::api(format!("{program} failed: {e}"))),
        }
    };
    for r in readers {
        let _ = r.join();
    }
    let output = collected.lock().unwrap().clone();
    log_debug!("[setup:{step}] exit={:?}", status.code());
    Ok(Outcome { success: status.success(), output })
}

/// Runs a program hidden and returns its output without streaming it (for quick checks,
/// and for commands whose output contains tokens).
fn run_quiet(program: &str, args: &[String], timeout: Duration) -> Option<(bool, String)> {
    let mut cmd = hidden_command(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    let mut so = child.stdout.take()?;
    let mut se = child.stderr.take()?;
    let t1 = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = so.read_to_end(&mut v);
        v
    });
    let t2 = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = se.read_to_end(&mut v);
        v
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(30)),
            Err(_) => return None,
        }
    };
    let mut text = String::from_utf8_lossy(&t1.join().unwrap_or_default()).to_string();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&t2.join().unwrap_or_default()));
    Some((status.success(), text))
}

fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Path to scoop.ps1 if Scoop is installed.
pub fn find_scoop() -> Option<PathBuf> {
    for root in config::scoop_roots() {
        for p in [
            root.join(r"apps\scoop\current\bin\scoop.ps1"),
            root.join(r"shims\scoop.ps1"),
        ] {
            let p = if p.is_file() { p } else { config::without_scoop_junction(&p) };
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Git is needed by Scoop to add extra buckets.
fn find_git() -> Option<PathBuf> {
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path_var).map(|d| d.join(name)));
    }
    for root in config::scoop_roots() {
        candidates.push(root.join("shims").join(name));
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Ok(pf) = std::env::var(var) {
            candidates.push(PathBuf::from(&pf).join(r"Git\cmd\git.exe"));
            candidates.push(PathBuf::from(&pf).join(r"Programs\Git\cmd\git.exe"));
        }
    }
    candidates.into_iter().find(|c| c.is_file())
}

/// Where the Twitch CLI keeps its settings (same rules as the CLI itself:
/// ~/.twitch-cli if that folder exists, otherwise %APPDATA%\twitch-cli).
pub fn cli_config_path() -> Option<PathBuf> {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).ok().map(PathBuf::from);
    if let Some(h) = &home {
        let legacy = h.join(".twitch-cli");
        if legacy.is_dir() {
            return Some(legacy.join(".twitch-cli.env"));
        }
    }
    let cfg_dir = std::env::var("APPDATA")
        .ok()
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".config")))?;
    Some(cfg_dir.join("twitch-cli").join(".twitch-cli.env"))
}

fn read_env_file(path: &Path) -> HashMap<String, String> {
    let mut m = HashMap::new();
    if let Ok(text) = std::fs::read_to_string(path) {
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                m.insert(k.trim().to_ascii_lowercase(), v.trim().trim_matches('"').to_string());
            }
        }
    }
    m
}

struct CliLogin {
    configured: bool,
    client_id: Option<String>,
    logged_in: bool,
    has_scope: bool,
}

fn read_cli_login(path: Option<&Path>) -> CliLogin {
    let m = path.map(read_env_file).unwrap_or_default();
    let get = |k: &str| {
        m.get(k)
            .cloned()
            .or_else(|| std::env::var(format!("TWITCH_{}", k.to_ascii_uppercase())).ok())
            .filter(|s| !s.is_empty())
    };
    let client_id = get("clientid");
    let configured = client_id.is_some() && get("clientsecret").is_some();
    // App tokens have no refresh token, so this means a user login.
    // (Very old CLI versions saved non-expiring tokens with expiration 0 and no refresh token.)
    let logged_in = get("accesstoken").is_some()
        && (get("refreshtoken").is_some() || get("tokenexpiration").as_deref() == Some("0"));
    let has_scope = get("tokenscopes").map(|s| s.contains(SCOPE)).unwrap_or(false);
    CliLogin { configured, client_id, logged_in, has_scope }
}

fn hint(id: &str) -> String {
    if id.len() > 8 {
        format!("{}…{}", &id[..4], &id[id.len() - 4..])
    } else {
        "set".into()
    }
}

fn cli_version(exe: &str) -> Option<String> {
    let (_, out) = run_quiet(exe, &["version".into()], Duration::from_secs(15))?;
    let line = out.lines().map(str::trim).find(|l| !l.is_empty())?.to_string();
    line.to_ascii_lowercase().contains("twitch").then_some(line)
}

/// Throwaway folder used by the simulated setup.
fn sandbox_dir() -> PathBuf {
    std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("TwitchStreamManager")
        .join("setup-simulation")
}

fn sandbox_config() -> PathBuf {
    sandbox_dir().join(".twitch-cli.env")
}

fn reset_sandbox() {
    let dir = sandbox_dir();
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
}

/// The CLI the wizard should use for the configure/login/test steps.
/// Simulation: the real CLI (if any) with the sandbox config. None = no CLI to use.
fn wizard_cli(state: &AppState) -> Option<TwitchCli> {
    let exe = state.cli_path.read().unwrap().clone()?;
    let mut cli = TwitchCli::new(exe);
    if state.cfg.simulate_setup {
        cli.config = Some(sandbox_config());
    }
    Some(cli)
}

fn port_free(port: u16) -> bool {
    std::net::TcpListener::bind(("0.0.0.0", port)).is_ok()
}

fn redact(text: &str, secrets: &[&str]) -> String {
    let mut t = text.to_string();
    for s in secrets {
        if !s.is_empty() {
            t = t.replace(s, "<secret>");
        }
    }
    t
}

/// The most useful line of CLI output, for error messages.
fn cli_said(out: &str) -> String {
    let lines: Vec<String> = out.lines().map(sanitize).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    let best = lines
        .iter()
        .find(|l| l.to_ascii_lowercase().contains("error") || l.contains("{\"status\""))
        .or_else(|| lines.last())
        .cloned()
        .unwrap_or_default();
    best.chars().take(220).collect()
}

enum CheckFailure {
    /// Twitch answered and said no, with the real reason.
    Reject(String),
    /// The CLI is too old to run the check.
    CantCheck,
    /// Something on this PC got in the way.
    Other(String),
}

fn classify_check_failure(out: &str) -> CheckFailure {
    let l = out.to_ascii_lowercase();
    if l.contains("invalid client secret") {
        CheckFailure::Reject("Twitch says the Client Secret is wrong. Only the newest secret works: if New Secret was clicked again after copying, copy the one shown now (or click New Secret once more and paste that).".into())
    } else if l.contains("invalid client") {
        CheckFailure::Reject("Twitch doesn't accept that Client ID. Copy it again from your app's Manage page, and check the app's Client Type is Confidential (Public apps can't be used here).".into())
    } else if l.contains("triggering configuration") || l.contains("client id:") {
        CheckFailure::Other("The Twitch CLI asked for the Client ID in a terminal instead of taking it from the app.".into())
    } else if l.contains("unknown flag") {
        CheckFailure::CantCheck
    } else if l.contains("shim:") {
        CheckFailure::Other("The Twitch CLI couldn't start through Scoop's shim. Close this app and open it again from the Start menu (not from the installer's last page), then try again.".into())
    } else if l.contains("x509") || l.contains("certificate") {
        CheckFailure::Other("A secure connection to Twitch was blocked. This is usually antivirus \"web shield\"/HTTPS scanning or a VPN/proxy. Turn it off for a moment or allow twitch.exe, then try again.".into())
    } else if ["dial tcp", "no such host", "timeout", "deadline exceeded", "connection refused", "connectex"].iter().any(|k| l.contains(k)) {
        CheckFailure::Other("Couldn't reach Twitch (id.twitch.tv). Check your internet connection, firewall or VPN, then try again.".into())
    } else if l.contains("status\":429") || l.contains("too many requests") {
        CheckFailure::Other("Twitch is rate limiting right now. Wait a minute and try again.".into())
    } else {
        CheckFailure::Other("Couldn't confirm the Client ID and Secret with Twitch.".into())
    }
}

// ---------------------------------------------------------------- commands

#[tauri::command(async)]
pub fn setup_status(state: State<AppState>, begin: Option<bool>) -> SetupStatus {
    let sim = state.cfg.simulate_setup;
    // Look again every time: the user may have installed it while the app was open.
    let resolved = config::resolve_twitch_cli(&state.cfg.twitch_cli_path);
    *state.cli_path.write().unwrap() = resolved.clone();
    let cfg_path = cli_config_path();
    let login = read_cli_login(cfg_path.as_deref());
    let version = resolved.as_deref().and_then(cli_version);

    let reason = if resolved.is_none() {
        "missing"
    } else if !login.configured || !login.logged_in {
        // A missing scope alone doesn't open the wizard (the scope list format has changed
        // between CLI versions); the wizard's Log in step still shows it as not done.
        "incomplete"
    } else {
        "ok"
    };
    let status = SetupStatus {
        simulate: sim,
        needs_setup: sim || reason != "ok",
        reason,
        scoop_path: find_scoop().map(|p| p.display().to_string()),
        git_path: find_git().map(|p| p.display().to_string()),
        cli_path: resolved,
        cli_version: version,
        configured: login.configured,
        client_id_hint: login.client_id.as_deref().map(hint),
        logged_in: login.logged_in,
        has_scope: login.has_scope,
        cli_config_path: cfg_path.map(|p| p.display().to_string()),
        login_port: LOGIN_PORT,
        scope: SCOPE,
    };
    log_info!(
        "Setup status: reason={} simulate={} scoop={:?} git={:?} cli={:?} configured={} logged_in={} scope={}",
        status.reason,
        sim,
        status.scoop_path,
        status.git_path,
        status.cli_path,
        status.configured,
        status.logged_in,
        status.has_scope
    );
    if sim && begin.unwrap_or(false) {
        reset_sandbox();
    }
    status
}

/// Step 1: install Scoop.
#[tauri::command(async)]
pub fn setup_install_scoop(app: AppHandle, state: State<AppState>) -> Result<StepDone, AppError> {
    const STEP: &str = "scoop";
    let sim = state.cfg.simulate_setup;
    emit(&app, STEP, "Checking PowerShell, permissions and network…");
    let checks = r#"
"CHECK psversion=$($PSVersionTable.PSVersion.Major)"
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
"CHECK admin=$admin"
$mp = Get-ExecutionPolicy -Scope MachinePolicy; $up = Get-ExecutionPolicy -Scope UserPolicy
$cu = Get-ExecutionPolicy -Scope CurrentUser; $lm = Get-ExecutionPolicy -Scope LocalMachine
$eff = 'Restricted'; foreach ($p in @($mp, $up, $cu, $lm)) { if ("$p" -ne 'Undefined') { $eff = "$p"; break } }
"CHECK policy=$eff"
"CHECK gpo=$((("$mp" -ne 'Undefined') -or ("$up" -ne 'Undefined')))"
"CHECK robocopy=$([bool](Get-Command robocopy -ErrorAction SilentlyContinue))"
try { Invoke-WebRequest -Uri 'URL' -UseBasicParsing -TimeoutSec 20 | Out-Null; "CHECK network=True" }
catch { "CHECK network=False"; "CHECK neterr=$($_.Exception.Message)" }
"#
    .replace("URL", SCOOP_INSTALL_URL);
    let out = run_streaming(&app, &state.setup, STEP, &powershell_exe(), &ps_args(&checks), "Pre-install checks (PowerShell)", SHORT_TIMEOUT)?;
    let mut c: HashMap<String, String> = HashMap::new();
    for line in out.output.lines() {
        if let Some((k, v)) = line.trim().strip_prefix("CHECK ").and_then(|l| l.split_once('=')) {
            c.insert(k.to_string(), v.to_string());
        }
    }
    let is = |k: &str| c.get(k).map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false);
    let ps: u32 = c.get("psversion").and_then(|v| v.parse().ok()).unwrap_or(0);
    let policy = c.get("policy").cloned().unwrap_or_else(|| "Unknown".into());
    let policy_ok = ["RemoteSigned", "Unrestricted", "Bypass"].iter().any(|p| p.eq_ignore_ascii_case(&policy));

    if ps < 5 {
        return Err(AppError::setup("Scoop needs Windows PowerShell 5 or newer, which this PC doesn't have."));
    }
    if is("admin") {
        return Err(AppError::setup(
            "This app is running as administrator, and Scoop refuses to install that way. Close the app and open it normally (not \"Run as administrator\"), then try again.",
        ));
    }
    if !policy_ok && is("gpo") {
        return Err(AppError::setup(format!(
            "Your PC's group policy sets the PowerShell execution policy to {policy}, which blocks Scoop. Ask whoever manages this PC to allow RemoteSigned."
        )));
    }
    if !is("robocopy") {
        return Err(AppError::setup("Scoop needs robocopy.exe from C:\\Windows\\System32, which wasn't found."));
    }
    if !is("network") {
        let e = c.get("neterr").cloned().unwrap_or_default();
        return Err(AppError::api(format!("Couldn't reach {SCOOP_INSTALL_URL}. Check your internet connection. {e}")));
    }
    emit(&app, STEP, &format!("Checks passed: PowerShell {ps}, not admin, execution policy {policy}, network OK."));

    let existing = find_scoop();
    if sim {
        if let Some(p) = &existing {
            emit(&app, STEP, &format!("[Simulation] Real PC: Scoop is already installed at {}", p.display()));
        }
        if !policy_ok {
            emit(&app, STEP, "[Simulation] Would run: Set-ExecutionPolicy RemoteSigned -Scope CurrentUser");
        }
        emit(&app, STEP, &format!("[Simulation] Would download and run the Scoop installer from {SCOOP_INSTALL_URL}"));
        for l in ["Initializing...", "Downloading...", "Extracting...", "Creating shim...", "Adding ~\\scoop\\shims to your path.", "Scoop was installed successfully!"] {
            sleep_ms(450);
            emit(&app, STEP, &format!("[Simulation] {l}"));
        }
        return Ok(StepDone { message: "Scoop installed (simulated)".into(), path: None, simulated: true });
    }

    if let Some(p) = existing {
        emit(&app, STEP, &format!("Scoop is already installed at {}", p.display()));
        return Ok(StepDone { message: "Scoop is already installed".into(), path: Some(p.display().to_string()), simulated: false });
    }

    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
if (-not {policy_ok}) {{
  try {{ Set-ExecutionPolicy -ExecutionPolicy RemoteSigned -Scope CurrentUser -Force; 'Set the PowerShell execution policy to RemoteSigned for your user (Scoop needs this).' }}
  catch {{ "Couldn't change the execution policy: $($_.Exception.Message)" }}
}}
'Downloading the Scoop installer...'
$installer = Invoke-RestMethod -Uri '{SCOOP_INSTALL_URL}' -UseBasicParsing
& ([scriptblock]::Create($installer))
"#,
        policy_ok = if policy_ok { "$true" } else { "$false" }
    );
    let out = run_streaming(&app, &state.setup, STEP, &powershell_exe(), &ps_args(&script), "Install Scoop (irm get.scoop.sh | iex)", INSTALL_TIMEOUT)?;
    match find_scoop() {
        Some(p) => Ok(StepDone { message: "Scoop installed".into(), path: Some(p.display().to_string()), simulated: false }),
        None => {
            let last = out.output.lines().rev().find(|l| !l.trim().is_empty() && !l.contains("Abort")).unwrap_or("").to_string();
            Err(AppError::setup(format!("Scoop didn't install. {last}")))
        }
    }
}

/// Step 2: install the Twitch CLI with Scoop.
#[tauri::command(async)]
pub fn setup_install_cli(app: AppHandle, state: State<AppState>) -> Result<StepDone, AppError> {
    const STEP: &str = "cli";
    let sim = state.cfg.simulate_setup;
    let scoop = find_scoop();
    let git = find_git();
    emit(&app, STEP, &format!("Git: {}", git.as_ref().map(|g| g.display().to_string()).unwrap_or_else(|| "not found (installing straight from the manifest instead of adding the bucket)".into())));

    // Real network check: read the bucket's manifest to see which version Scoop will install.
    let check = format!(
        "try {{ $m = Invoke-RestMethod -Uri {} -UseBasicParsing -TimeoutSec 20; \"CHECK version=$($m.version)\" }} catch {{ \"CHECK neterr=$($_.Exception.Message)\" }}",
        ps_quote(MANIFEST_URL)
    );
    let out = run_streaming(&app, &state.setup, STEP, &powershell_exe(), &ps_args(&check), "Check the Twitch CLI Scoop bucket", SHORT_TIMEOUT)?;
    let latest = out.output.lines().find_map(|l| l.trim().strip_prefix("CHECK version=").map(str::to_string));
    match &latest {
        Some(v) => emit(&app, STEP, &format!("Latest Twitch CLI in the bucket: {v}")),
        None => {
            let e = out.output.lines().find_map(|l| l.trim().strip_prefix("CHECK neterr=").map(str::to_string)).unwrap_or_default();
            return Err(AppError::api(format!("Couldn't reach GitHub to download the Twitch CLI. Check your internet connection. {e}")));
        }
    }

    let existing = config::resolve_twitch_cli(&state.cfg.twitch_cli_path);
    if sim {
        emit(&app, STEP, &format!("[Simulation] Real PC: Scoop {}", scoop.as_ref().map(|p| format!("found at {}", p.display())).unwrap_or_else(|| "not installed".into())));
        if git.is_some() {
            emit(&app, STEP, &format!("[Simulation] Would run: scoop bucket add twitch {BUCKET_URL}"));
            emit(&app, STEP, "[Simulation] Would run: scoop install twitch-cli");
        } else {
            emit(&app, STEP, &format!("[Simulation] Would run: scoop install {MANIFEST_URL}"));
        }
        for l in ["Installing 'twitch-cli' (64bit)", "Downloading twitch-cli_Windows_x86_64.zip", "Checking hash... ok.", "Extracting... done.", "Creating shim for 'twitch'.", "'twitch-cli' was installed successfully!"] {
            sleep_ms(400);
            emit(&app, STEP, &format!("[Simulation] {l}"));
        }
        let msg = match &existing {
            Some(p) => {
                *state.cli_path.write().unwrap() = Some(p.clone());
                emit(&app, STEP, &format!("[Simulation] The next steps use your real Twitch CLI ({p}) with a separate test login, so your real login isn't touched."));
                "Twitch CLI installed (simulated)".to_string()
            }
            None => {
                emit(&app, STEP, "[Simulation] No real Twitch CLI on this PC, so the next steps are fully simulated.");
                "Twitch CLI installed (simulated, no real CLI found)".to_string()
            }
        };
        return Ok(StepDone { message: msg, path: existing, simulated: true });
    }

    if let Some(p) = existing {
        emit(&app, STEP, &format!("Twitch CLI is already installed at {p}"));
        *state.cli_path.write().unwrap() = Some(p.clone());
        return Ok(StepDone { message: "Twitch CLI is already installed".into(), path: Some(p), simulated: false });
    }
    let scoop = scoop.ok_or_else(|| AppError::setup("Scoop isn't installed yet. Go back to step 1."))?;
    let scoop_cmd = |args: &str| ps_args(&format!("& {} {args}", ps_quote(&scoop.display().to_string())));

    if git.is_some() {
        let out = run_streaming(&app, &state.setup, STEP, &powershell_exe(), &scoop_cmd(&format!("bucket add twitch {BUCKET_URL}")), &format!("scoop bucket add twitch {BUCKET_URL}"), INSTALL_TIMEOUT)?;
        if !out.success && !out.output.to_ascii_lowercase().contains("already exists") {
            emit(&app, STEP, "Adding the bucket failed, installing straight from the manifest instead.");
            run_streaming(&app, &state.setup, STEP, &powershell_exe(), &scoop_cmd(&format!("install {MANIFEST_URL}")), &format!("scoop install {MANIFEST_URL}"), INSTALL_TIMEOUT)?;
        } else {
            run_streaming(&app, &state.setup, STEP, &powershell_exe(), &scoop_cmd("install twitch-cli"), "scoop install twitch-cli", INSTALL_TIMEOUT)?;
        }
    } else {
        run_streaming(&app, &state.setup, STEP, &powershell_exe(), &scoop_cmd(&format!("install {MANIFEST_URL}")), &format!("scoop install {MANIFEST_URL}"), INSTALL_TIMEOUT)?;
    }

    let found = config::resolve_twitch_cli(&state.cfg.twitch_cli_path)
        .ok_or_else(|| AppError::setup("Scoop finished but twitch.exe still can't be found. Open Details for Scoop's output."))?;
    if let Some(v) = cli_version(&found) {
        emit(&app, STEP, &format!("Installed: {v}"));
    }
    *state.cli_path.write().unwrap() = Some(found.clone());
    Ok(StepDone { message: "Twitch CLI installed".into(), path: Some(found), simulated: false })
}

/// Step 3: check the Client ID and Secret with Twitch, then save them in the CLI.
#[tauri::command(async)]
pub fn setup_configure(
    app: AppHandle,
    state: State<AppState>,
    client_id: String,
    client_secret: String,
) -> Result<StepDone, AppError> {
    const STEP: &str = "app";
    let sim = state.cfg.simulate_setup;
    let id = client_id.trim().to_string();
    let secret = client_secret.trim().to_string();
    let valid = |s: &str| (30..=31).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric());
    if !valid(&id) {
        return Err(AppError::setup("That doesn't look like a Client ID. It's 30 letters and numbers, shown under your app's Manage page."));
    }
    if !valid(&secret) {
        return Err(AppError::setup("That doesn't look like a Client Secret. Click New Secret on your app's Manage page and copy it."));
    }

    let Some(cli) = wizard_cli(&state) else {
        if sim {
            emit(&app, STEP, "[Simulation] No real Twitch CLI, so the credential check is simulated.");
            sleep_ms(800);
            return Ok(StepDone { message: "Client ID and Secret saved (simulated)".into(), path: None, simulated: true });
        }
        return Err(AppError::setup("The Twitch CLI isn't installed yet. Go back to step 2."));
    };

    // Ask Twitch for an app token into a throwaway file: proves the ID and Secret work
    // without changing the CLI's real settings.
    emit(&app, STEP, "Checking your Client ID and Secret with Twitch…");
    let tmp = std::env::temp_dir().join(format!("tcp-check-{}.env", std::process::id()));
    // The ID and Secret must also be IN the file: Twitch CLI 1.1.24 (what Scoop installs) looks at
    // the config before it applies --client-id/--secret, and with an empty config it stops to ask
    // for them interactively ("Client ID:"), which fails because there's no terminal.
    let _ = std::fs::write(&tmp, format!("CLIENTID={id}\nCLIENTSECRET={secret}\n"));
    let args: Vec<String> = vec![
        "token".into(),
        "--client-id".into(),
        id.clone(),
        "--secret".into(),
        secret.clone(),
        "--config".into(),
        tmp.display().to_string(),
    ];
    let res = run_quiet(&cli.exe, &args, SHORT_TIMEOUT);
    let _ = std::fs::remove_file(&tmp);
    let (_, out) = res.ok_or_else(|| {
        AppError::setup(format!(
            "The Twitch CLI didn't start or didn't answer within a minute ({}). Check your internet connection, then try again.",
            cli.exe
        ))
    })?;
    // The CLI sends the secret in the request URL, and Go network errors print that URL.
    // Never let it reach the screen or the log.
    let out = redact(&out, &[&secret]);
    if !out.to_ascii_lowercase().contains("app access token") {
        let said = cli_said(&out);
        for line in out.lines().map(sanitize).filter(|l| !l.trim().is_empty()) {
            emit(&app, STEP, &line);
        }
        match classify_check_failure(&out) {
            CheckFailure::Reject(msg) => return Err(AppError::setup(msg)),
            // Old CLI without the --client-id/--secret flags: skip the check, the login step
            // in the next step proves the ID and Secret anyway.
            CheckFailure::CantCheck => {
                emit(&app, STEP, "This Twitch CLI version can't check the ID and Secret on its own; the login in the next step will.");
            }
            CheckFailure::Other(msg) => {
                return Err(AppError::setup(if said.is_empty() { msg } else { format!("{msg} The Twitch CLI said: \"{said}\"") }))
            }
        }
    } else {
        emit(&app, STEP, "Twitch accepted the Client ID and Secret.");
    }

    if sim {
        let file = sandbox_config();
        let _ = std::fs::create_dir_all(sandbox_dir());
        std::fs::write(&file, format!("CLIENTID={id}\nCLIENTSECRET={secret}\n"))
            .map_err(|e| AppError::api(format!("Couldn't write the simulation sandbox: {e}")))?;
        emit(&app, STEP, "[Simulation] Would run: twitch configure -i <Client ID> -s <Client Secret>");
        emit(&app, STEP, &format!("[Simulation] Saved to the sandbox instead: {}", file.display()));
        return Ok(StepDone { message: "Client ID and Secret checked (saved to the simulation sandbox)".into(), path: None, simulated: true });
    }

    let args: Vec<String> = vec!["configure".into(), "-i".into(), id.clone(), "-s".into(), secret];
    let out = run_streaming(&app, &state.setup, STEP, &cli.exe, &args, "twitch configure -i <Client ID> -s <Client Secret>", SHORT_TIMEOUT)?;
    if !read_cli_login(cli_config_path().as_deref()).configured {
        return Err(AppError::setup(format!("The Twitch CLI didn't save the settings. {}", out.output.trim())));
    }
    Ok(StepDone { message: "Client ID and Secret saved".into(), path: None, simulated: false })
}

/// Step 4: log in. The CLI opens the browser and catches Twitch's reply on
/// http://localhost:3000 by itself, so the user only clicks Authorize.
#[tauri::command(async)]
pub fn setup_login(app: AppHandle, state: State<AppState>, switch_account: Option<bool>) -> Result<StepDone, AppError> {
    const STEP: &str = "login";
    let sim = state.cfg.simulate_setup;
    let Some(cli) = wizard_cli(&state) else {
        if sim {
            emit(&app, STEP, "[Simulation] No real Twitch CLI, so the browser login is simulated.");
            emit(&app, STEP, &format!("[Simulation] Would run: twitch token -u -s \"{SCOPE}\""));
            for _ in 0..6 {
                if state.setup.cancel.swap(false, Ordering::SeqCst) {
                    return Err(AppError { kind: "cancelled", message: "Cancelled".into() });
                }
                sleep_ms(500);
            }
            return Ok(StepDone { message: "Logged in (simulated)".into(), path: None, simulated: true });
        }
        return Err(AppError::setup("The Twitch CLI isn't installed yet. Go back to step 2."));
    };
    if !port_free(LOGIN_PORT) {
        return Err(AppError::setup(format!(
            "Port {LOGIN_PORT} is being used by another program, and the Twitch login needs it. Close programs like local web servers or dev tools and try again."
        )));
    }
    let mut args: Vec<String> = vec!["token".into(), "-u".into(), "-s".into(), SCOPE.into()];
    if switch_account.unwrap_or(false) {
        args.push("--forceverify".into());
    }
    let args = cli.full_args(&args);
    let shown = format!("twitch token -u -s \"{SCOPE}\"{}", if sim { " (sandbox config)" } else { "" });
    let out = run_streaming(&app, &state.setup, STEP, &cli.exe, &args, &shown, LOGIN_TIMEOUT)?;
    let lower = out.output.to_ascii_lowercase();
    if lower.contains("successfully generated user access token") {
        let cfg = if sim { Some(sandbox_config()) } else { cli_config_path() };
        let login = read_cli_login(cfg.as_deref());
        if !login.has_scope {
            log_warn!("Login finished but the scope list doesn't show {SCOPE}");
        }
        return Ok(StepDone { message: if sim { "Logged in (sandbox login)".into() } else { "Logged in".into() }, path: None, simulated: sim });
    }
    Err(AppError::setup(if lower.contains("client type") && lower.contains("public") {
        "Your Twitch app's Client Type is Public. Open it on the developer console, set Client Type to Confidential, save, and try again."
    } else if lower.contains("bind") || lower.contains("only one usage") {
        "Port 3000 is being used by another program. Close it and try again."
    } else if lower.contains("redirect") {
        "Twitch rejected the redirect URL. Your app's OAuth Redirect URL must be exactly http://localhost:3000."
    } else if lower.contains("access_denied") || lower.contains("denied") {
        "The login was cancelled in the browser. Click Log in with Twitch to try again."
    } else {
        "The login didn't finish. Open Details to see what the Twitch CLI said, then try again."
    }))
}

/// Cancels the running step (used while waiting for the browser login).
#[tauri::command]
pub fn setup_cancel(state: State<AppState>) {
    log_info!("Setup: cancel requested");
    state.setup.cancel.store(true, Ordering::SeqCst);
}

/// Step 5: a real API call with the new login.
#[tauri::command(async)]
pub fn setup_test(app: AppHandle, state: State<AppState>) -> Result<TwitchUser, AppError> {
    const STEP: &str = "test";
    let sim = state.cfg.simulate_setup;
    let Some(cli) = wizard_cli(&state) else {
        if sim {
            emit(&app, STEP, "[Simulation] Would run: twitch api get users");
            sleep_ms(700);
            return Ok(TwitchUser {
                id: "000000000".into(),
                login: "simulated_streamer".into(),
                display_name: "Simulated Streamer".into(),
                profile_image_url: String::new(),
            });
        }
        return Err(AppError::setup("The Twitch CLI isn't installed yet. Go back to step 2."));
    };
    emit(&app, STEP, &format!("> twitch api get users{}", if sim { " (sandbox config)" } else { "" }));
    let user = cli.own_user()?;
    emit(&app, STEP, &format!("Logged in as {} (channel ID {})", user.display_name, user.id));
    Ok(user)
}

/// Called when the wizard closes after the last step.
#[tauri::command(async)]
pub fn setup_finish(state: State<AppState>) {
    if state.cfg.simulate_setup {
        let _ = std::fs::remove_dir_all(sandbox_dir());
        log_info!("Simulated setup finished, sandbox removed. Nothing on this PC was changed.");
        // Point the app back at whatever is really on the PC.
        *state.cli_path.write().unwrap() = config::resolve_twitch_cli(&state.cfg.twitch_cli_path);
        return;
    }
    *state.cli_path.write().unwrap() = config::resolve_twitch_cli(&state.cfg.twitch_cli_path);
    if state.cfg.broadcaster_id.is_none() {
        // The login may be a different account now.
        *state.broadcaster_id.lock().unwrap() = None;
    }
    log_info!("Setup finished");
}

/// "Specify Path": the user points at the folder (or exe) of an existing Twitch CLI.
#[tauri::command(async)]
pub fn setup_use_cli_path(app: AppHandle, state: State<AppState>, path: String) -> Result<StepDone, AppError> {
    const STEP: &str = "path";
    let sim = state.cfg.simulate_setup;
    let input = path.trim().trim_matches('"').to_string();
    if input.is_empty() {
        return Err(AppError::setup("Type or choose the folder that has twitch.exe in it."));
    }
    emit(&app, STEP, &format!("Looking for twitch.exe in {input}"));
    let exe = config::find_cli_in(&input)
        .ok_or_else(|| AppError::setup("No twitch.exe in that folder. Choose the folder that has twitch.exe in it (for Scoop that's usually C:\\Users\\<you>\\scoop\\shims)."))?;
    let exe_s = exe.display().to_string();
    let version = cli_version(&exe_s).ok_or_else(|| AppError::setup(format!("{exe_s} isn't the Twitch CLI (it didn't answer \"twitch version\").")))?;
    emit(&app, STEP, &format!("Found {exe_s} ({version})"));

    if sim {
        emit(&app, STEP, &format!("[Simulation] Would save twitch_cli_path={exe_s} to config.ini"));
        *state.cli_path.write().unwrap() = Some(exe_s.clone());
        return Ok(StepDone { message: format!("Found {version} (simulated, config.ini not changed)"), path: Some(exe_s), simulated: true });
    }
    config::set_value(&state.cfg.path, "twitch_cli_path", &exe_s)
        .map_err(|e| AppError::api(format!("Found it, but couldn't save config.ini: {e}")))?;
    log_info!("Saved twitch_cli_path={exe_s}");
    *state.cli_path.write().unwrap() = Some(exe_s.clone());
    Ok(StepDone { message: format!("Using {version}"), path: Some(exe_s), simulated: false })
}

/// Folder picker for "Specify Path".
#[tauri::command(async)]
pub fn pick_folder(app: AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    app.dialog()
        .file()
        .set_title("Choose the folder that has twitch.exe")
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_tokens() {
        assert_eq!(sanitize("2024/01/01 User Access Token: abc123"), "2024/01/01 User Access Token: (hidden)");
        assert_eq!(sanitize("\u{1b}[93mRefresh Token: \u{1b}[0mxyz"), "Refresh Token: (hidden)");
        assert_eq!(sanitize("Installing 'twitch-cli'\r"), "Installing 'twitch-cli'");
    }

    #[test]
    fn classifies_check_failures() {
        let secret = "i6sonqrmywjnf839nyz32c6g5dncjh";
        let net = format!("Error: Error processing request: Post \"https://id.twitch.tv/oauth2/token?client_id=x&client_secret={secret}&grant_type=client_credentials\": dial tcp: lookup id.twitch.tv: no such host");
        let r = redact(&net, &[secret]);
        assert!(!r.contains(secret) && r.contains("<secret>"));
        assert!(matches!(classify_check_failure(&r), CheckFailure::Other(m) if m.contains("Couldn't reach")));
        let rej = r#"Error: API responded with an error while revoking token: {"status":403,"message":"invalid client secret"}"#;
        assert!(matches!(classify_check_failure(rej), CheckFailure::Reject(m) if m.contains("Client Secret is wrong")));
        assert!(matches!(classify_check_failure("Error: unknown flag: --client-id"), CheckFailure::CantCheck));
        assert!(matches!(classify_check_failure("Shim: Could not create process with command"), CheckFailure::Other(m) if m.contains("shim")));
        assert!(cli_said(rej).contains("invalid client secret"));
    }

    #[test]
    fn encodes_like_powershell() {
        // [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes("dir"))
        assert_eq!(encode_ps("dir"), "ZABpAHIA");
    }

    #[test]
    fn reads_cli_login() {
        let dir = std::env::temp_dir().join(format!("tcp-login-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join(".twitch-cli.env");
        std::fs::write(&f, "ACCESSTOKEN=a\nCLIENTID=x\nCLIENTSECRET=y\nREFRESHTOKEN=r\nTOKENSCOPES=[channel:manage:broadcast]\n").unwrap();
        let l = read_cli_login(Some(&f));
        assert!(l.configured && l.logged_in && l.has_scope);
        std::fs::write(&f, "CLIENTID=x\nCLIENTSECRET=y\nACCESSTOKEN=a\n").unwrap();
        let l = read_cli_login(Some(&f));
        assert!(l.configured && !l.logged_in);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
