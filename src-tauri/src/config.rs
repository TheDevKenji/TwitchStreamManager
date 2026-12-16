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

    let debug = matches!(
        map.get("debug").map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("true") | Some("1") | Some("yes") | Some("on")
    );
    let broadcaster_id = map
        .get("broadcaster_id")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let twitch_cli_path = map
        .get("twitch_cli_path")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "twitch".to_string());

    Config { debug, broadcaster_id, twitch_cli_path, path }
}

/// Finds the Twitch CLI. Apps started from Explorer can have an old PATH
/// (e.g. Scoop installed after you logged in), so we also check Scoop's
/// usual folders directly. Every path tried is logged.
pub fn resolve_twitch_cli(configured: &str) -> String {
    let configured = configured.trim();
    let mut tried: Vec<String> = Vec::new();
    let is_plain_name = !configured.contains('\\') && !configured.contains('/');

    if !is_plain_name {
        let p = PathBuf::from(configured);
        if p.is_file() {
            crate::log_info!("Twitch CLI: using configured path {}", p.display());
            return configured.to_string();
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
    let mut scoop_roots: Vec<PathBuf> = Vec::new();
    if let Ok(s) = std::env::var("SCOOP") {
        scoop_roots.push(PathBuf::from(s));
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        scoop_roots.push(PathBuf::from(home).join("scoop"));
    }
    if let Ok(pd) = std::env::var("ProgramData") {
        scoop_roots.push(PathBuf::from(pd).join("scoop")); // global Scoop installs
    }
    for root in &scoop_roots {
        candidates.push(root.join("shims").join("twitch.exe"));
        candidates.push(root.join("apps").join("twitch-cli").join("current").join("twitch.exe"));
    }

    for c in candidates {
        if c.is_file() {
            crate::log_info!("Twitch CLI: found {}", c.display());
            return c.display().to_string();
        }
        tried.push(c.display().to_string());
    }

    crate::log_warn!(
        "Twitch CLI: not found. Tried {} locations:\n    {}",
        tried.len(),
        tried.join("\n    ")
    );
    configured.to_string()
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
    }
}
