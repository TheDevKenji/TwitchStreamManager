//! Reads `config.ini`, which lives next to the exe.
//! If the file is missing, a commented default one is written on first launch.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_INI: &str = r#"; Twitch Category Picker settings
; Lines starting with ; are comments. Restart the app after changing anything.

[general]
; true  = show a console window with live log output (for debugging)
; false = no console window (normal use)
debug=false

[setup]
; true  = always show the setup wizard on start and walk through every step
;         with the real checks, WITHOUT changing anything on this PC (no installs,
;         your Twitch CLI login and this file are left alone). For testing.
; false = normal: the wizard only opens when the Twitch CLI can't be found
;         or isn't fully set up
simulate_setup=false

[twitch]
; Your Twitch channel (broadcaster) ID. Leave blank and the app looks it up
; from your Twitch CLI login automatically.
broadcaster_id=

; Command or full path used to run the Twitch CLI.
; "twitch" = find it automatically (PATH, then Scoop's shims folder).
; Or give a full path, e.g. C:\Users\you\scoop\shims\twitch.exe
twitch_cli_path=twitch
"#;

#[derive(Debug, Clone)]
pub struct Config {
    pub debug: bool,
    pub simulate_setup: bool,
    pub broadcaster_id: Option<String>,
    pub twitch_cli_path: String,
    pub path: PathBuf,
}

/// Folder that holds the exe. Falls back to the current folder.
pub fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn parse(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let v = v.trim().trim_matches('"').to_string();
            out.insert(k.trim().to_ascii_lowercase(), v);
        }
    }
    out
}

pub fn load() -> Config {
    let path = app_dir().join("config.ini");
    if !path.exists() {
        // Best effort: if the folder isn't writable we just use defaults.
        let _ = fs::write(&path, DEFAULT_INI);
    }
    let text = fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT_INI.to_string());
    let map = parse(&text);

    // Older config.ini files don't have the [setup] section yet; add it so it's easy to find.
    if !map.contains_key("simulate_setup") {
        add_setup_section(&path, &text);
    }

    let flag = |key: &str| {
        matches!(
            map.get(key).map(|s| s.to_ascii_lowercase()).as_deref(),
            Some("true") | Some("1") | Some("yes") | Some("on")
        )
    };
    let debug = flag("debug");
    let simulate_setup = flag("simulate_setup");
    let broadcaster_id = map
        .get("broadcaster_id")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let twitch_cli_path = map
        .get("twitch_cli_path")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "twitch".to_string());

    Config { debug, simulate_setup, broadcaster_id, twitch_cli_path, path }
}

fn add_setup_section(path: &Path, text: &str) {
    let start = DEFAULT_INI.find("[setup]").unwrap_or(0);
    let end = DEFAULT_INI.find("[twitch]").unwrap_or(DEFAULT_INI.len());
    let block = &DEFAULT_INI[start..end];
    let new_text = match text.find("[twitch]") {
        Some(i) => format!("{}{}{}", &text[..i], block, &text[i..]),
        None => format!("{}\n\n{}", text.trim_end(), block.trim_end()),
    };
    let _ = fs::write(path, new_text);
}

/// Changes one `key=value` line in config.ini, keeping comments and layout.
/// Adds the key under [twitch] if it isn't there.
pub fn set_value(path: &Path, key: &str, value: &str) -> std::io::Result<()> {
    let text = fs::read_to_string(path).unwrap_or_else(|_| DEFAULT_INI.to_string());
    let mut done = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|raw| {
            let line = raw.trim_start();
            if !done && !line.starts_with(';') && !line.starts_with('#') {
                if let Some((k, _)) = line.split_once('=') {
                    if k.trim().eq_ignore_ascii_case(key) {
                        done = true;
                        return format!("{key}={value}");
                    }
                }
            }
            raw.to_string()
        })
        .collect();
    if !done {
        match lines.iter().position(|l| l.trim().eq_ignore_ascii_case("[twitch]")) {
            Some(i) => lines.insert(i + 1, format!("{key}={value}")),
            None => {
                lines.push("[twitch]".into());
                lines.push(format!("{key}={value}"));
            }
        }
    }
    fs::write(path, lines.join("\r\n") + "\r\n")
}

/// Scoop's root folders, most likely first: $SCOOP, ~/scoop, then the global install.
pub fn scoop_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(s) = std::env::var("SCOOP") {
        roots.push(PathBuf::from(s));
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        roots.push(PathBuf::from(home).join("scoop"));
    }
    if let Ok(pd) = std::env::var("ProgramData") {
        roots.push(PathBuf::from(pd).join("scoop")); // global Scoop installs
    }
    roots
}

/// Scoop's `apps\<app>\current` folder is a junction to the version folder. Processes started
/// by an installer with Windows' RedirectionGuard (Inno Setup turns it on and the app launched
/// at the end inherits it) can't follow junctions made by normal users, so `current\...` paths
/// look missing there. This swaps `current` for the real version folder (newest that has the file).
pub fn without_scoop_junction(p: &Path) -> PathBuf {
    let comps: Vec<_> = p.components().collect();
    let Some(i) = comps.iter().position(|c| c.as_os_str().eq_ignore_ascii_case("current")) else {
        return p.to_path_buf();
    };
    if i < 2 || !comps[i - 2].as_os_str().eq_ignore_ascii_case("apps") {
        return p.to_path_buf();
    }
    let app_dir: PathBuf = comps[..i].iter().collect();
    let rest: PathBuf = comps[i + 1..].iter().collect();
    let mut versions: Vec<(Vec<u64>, PathBuf)> = fs::read_dir(&app_dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| !e.file_name().eq_ignore_ascii_case("current"))
                .map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let key = name.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
                    (key, e.path().join(&rest))
                })
                .collect()
        })
        .unwrap_or_default();
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    versions.into_iter().map(|(_, c)| c).find(|c| c.is_file()).unwrap_or_else(|| p.to_path_buf())
}

/// Scoop puts a small "shim" exe in its shims folder that starts the real program.
/// That shim fails when started hidden from this app ("Shim: Could not create process"),
/// so if `p` is a shim we return the real exe it points at (from the `.shim` file next to it).
pub fn unshim(p: PathBuf) -> PathBuf {
    let shim_file = p.with_extension("shim");
    let Ok(text) = fs::read_to_string(&shim_file) else { return p };
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim().eq_ignore_ascii_case("path") {
                let target = PathBuf::from(v.trim().trim_matches('"'));
                let target = if target.is_file() { target } else { without_scoop_junction(&target) };
                if target.is_file() {
                    crate::log_info!("Twitch CLI: {} is a Scoop shim, using the real exe {}", p.display(), target.display());
                    return target;
                }
                crate::log_warn!("Twitch CLI: Scoop shim {} points at {}, which doesn't exist", p.display(), target.display());
            }
        }
    }
    p
}

/// The real twitch.exe inside a Scoop app folder (`apps\twitch-cli\current`). The zip
/// unpacks into a versioned subfolder, e.g. `current\twitch-cli_1.1.24_Windows_x86_64\twitch.exe`.
fn scoop_app_exes(app_dir: &Path, exe: &str) -> Vec<PathBuf> {
    let mut out = vec![app_dir.join(exe)];
    if let Ok(rd) = fs::read_dir(app_dir) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                out.push(e.path().join(exe));
            }
        }
    }
    out
}

/// Looks for twitch.exe in a folder the user picked (or a full path to the exe).
/// Accepts the CLI folder itself, a Scoop root, or a Scoop shims folder.
pub fn find_cli_in(input: &str) -> Option<PathBuf> {
    let p = PathBuf::from(input.trim().trim_matches('"'));
    if p.is_file() {
        let name = p.file_name()?.to_string_lossy().to_ascii_lowercase();
        return name.starts_with("twitch").then(|| unshim(p));
    }
    if !p.is_dir() {
        return None;
    }
    let exe = if cfg!(windows) { "twitch.exe" } else { "twitch" };
    let mut candidates = vec![p.join(exe), p.join("shims").join(exe)];
    candidates.extend(scoop_app_exes(&p.join("current"), exe));
    candidates.extend(scoop_app_exes(&p.join("apps").join("twitch-cli").join("current"), exe));
    candidates.extend(scoop_app_exes(&p.join("twitch-cli").join("current"), exe));
    // Unzipped release folders look like twitch-cli_1.1.24_Windows_x86_64\twitch.exe
    if let Ok(rd) = fs::read_dir(&p) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().to_ascii_lowercase().starts_with("twitch-cli") {
                candidates.push(e.path().join(exe));
            }
        }
    }
    candidates
        .into_iter()
        .map(|c| if c.is_file() { c } else { without_scoop_junction(&c) })
        .find(|c| c.is_file())
        .map(unshim)
}

/// Finds the Twitch CLI. Apps started from Explorer can have an old PATH
/// (e.g. Scoop installed after you logged in), so we also check Scoop's
/// usual folders directly. Every path tried is logged.
/// Returns the full path, or None if it isn't on this PC.
pub fn resolve_twitch_cli(configured: &str) -> Option<String> {
    let configured = configured.trim();
    let mut tried: Vec<String> = Vec::new();
    let is_plain_name = !configured.contains('\\') && !configured.contains('/');

    if !is_plain_name {
        let p = PathBuf::from(configured);
        if p.is_file() {
            crate::log_info!("Twitch CLI: using configured path {}", p.display());
            return Some(unshim(p).display().to_string());
        }
        tried.push(format!("{} (from config.ini, not found)", p.display()));
    }

    let exe_names: Vec<String> = if cfg!(windows) {
        let base = if is_plain_name { configured } else { "twitch" };
        if base.to_ascii_lowercase().ends_with(".exe") {
            vec![base.to_string()]
        } else {
            vec![format!("{base}.exe"), format!("{base}.cmd"), format!("{base}.bat")]
        }
    } else {
        vec![if is_plain_name { configured.to_string() } else { "twitch".to_string() }]
    };

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for n in &exe_names {
                candidates.push(dir.join(n));
            }
        }
    }
    for root in &scoop_roots() {
        candidates.push(root.join("shims").join("twitch.exe"));
        candidates.extend(scoop_app_exes(&root.join("apps").join("twitch-cli").join("current"), "twitch.exe"));
    }

    for c in candidates {
        let c = if c.is_file() { c } else { without_scoop_junction(&c) };
        if c.is_file() {
            crate::log_info!("Twitch CLI: found {}", c.display());
            return Some(unshim(c).display().to_string());
        }
        tried.push(c.display().to_string());
    }

    crate::log_warn!(
        "Twitch CLI: not found. Tried {} locations:\n    {}",
        tried.len(),
        tried.join("\n    ")
    );
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_default() {
        let m = parse(DEFAULT_INI);
        assert_eq!(m.get("debug").unwrap(), "false");
        assert_eq!(m.get("broadcaster_id").unwrap(), "");
        assert_eq!(m.get("twitch_cli_path").unwrap(), "twitch");
        assert_eq!(m.get("simulate_setup").unwrap(), "false");
    }

    #[test]
    fn follows_scoop_shims() {
        let dir = std::env::temp_dir().join(format!("tcp-shim-{}", std::process::id()));
        let real = dir.join("apps").join("twitch-cli").join("current").join("twitch-cli_1.1.24_Windows_x86_64");
        let shims = dir.join("shims");
        fs::create_dir_all(&real).unwrap();
        let exe = if cfg!(windows) { "twitch.exe" } else { "twitch" };
        fs::create_dir_all(&shims).unwrap();
        fs::write(real.join(exe), "").unwrap();
        fs::write(shims.join(exe), "").unwrap();
        fs::write(shims.join("twitch.shim"), format!("path = \"{}\"\n", real.join(exe).display())).unwrap();
        assert_eq!(unshim(shims.join(exe)), real.join(exe));
        assert_eq!(find_cli_in(&shims.display().to_string()).unwrap(), real.join(exe));
        // Scoop root without the shims folder: finds the exe in the versioned subfolder.
        fs::remove_dir_all(&shims).unwrap();
        assert_eq!(find_cli_in(&dir.display().to_string()).unwrap(), real.join(exe));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn skips_current_junction() {
        let dir = std::env::temp_dir().join(format!("tcp-junc-{}", std::process::id()));
        let app = dir.join("apps").join("twitch-cli");
        for v in ["1.1.9", "1.1.24"] {
            fs::create_dir_all(app.join(v).join("sub")).unwrap();
            fs::write(app.join(v).join("sub").join("twitch.exe"), "").unwrap();
        }
        // "current" missing/unreadable, like under RedirectionGuard
        let p = app.join("current").join("sub").join("twitch.exe");
        assert_eq!(without_scoop_junction(&p), app.join("1.1.24").join("sub").join("twitch.exe"));
        assert_eq!(without_scoop_junction(Path::new("C:/x/current/y")), PathBuf::from("C:/x/current/y"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_value_keeps_comments() {
        let dir = std::env::temp_dir().join(format!("tcp-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config.ini");
        fs::write(&p, DEFAULT_INI).unwrap();
        set_value(&p, "twitch_cli_path", r"C:\x\twitch.exe").unwrap();
        let t = fs::read_to_string(&p).unwrap();
        assert!(t.contains(r"twitch_cli_path=C:\x\twitch.exe"));
        assert!(t.contains("; Command or full path used to run the Twitch CLI."));
        assert_eq!(parse(&t).get("debug").unwrap(), "false");

        let old = DEFAULT_INI.replace(&DEFAULT_INI[DEFAULT_INI.find("[setup]").unwrap()..DEFAULT_INI.find("[twitch]").unwrap()], "");
        fs::write(&p, &old).unwrap();
        add_setup_section(&p, &old);
        assert_eq!(parse(&fs::read_to_string(&p).unwrap()).get("simulate_setup").unwrap(), "false");
        let _ = fs::remove_dir_all(&dir);
    }
}
