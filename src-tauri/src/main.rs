// No console window on Windows. A console is only opened when debug=true in config.ini.
#![windows_subsystem = "windows"]

mod config;
#[macro_use]
mod logger;
mod setup;
mod twitch;

use serde::Serialize;
use std::sync::{Mutex, RwLock};
use tauri::State;
use twitch::{AppError, CategoryPage, StreamChanges, StreamInfo, TwitchCli};

pub struct AppState {
    cfg: config::Config,
    /// Full path of the Twitch CLI, or None if it isn't on this PC.
    /// Updated by the setup wizard.
    cli_path: RwLock<Option<String>>,
    /// Broadcaster ID from config.ini, or looked up once from the CLI login.
    broadcaster_id: Mutex<Option<String>>,
    setup: setup::SetupState,
}

impl AppState {
    fn cli(&self) -> TwitchCli {
        let exe = self.cli_path.read().unwrap().clone();
        TwitchCli::new(exe.unwrap_or_else(|| self.cfg.twitch_cli_path.clone()))
    }

    fn broadcaster_id(&self) -> Result<String, AppError> {
        let mut guard = self.broadcaster_id.lock().unwrap();
        if let Some(id) = guard.as_ref() {
            return Ok(id.clone());
        }
        let id = self.cli().own_user_id()?;
        log_info!("Detected broadcaster ID {id} from Twitch CLI login");
        *guard = Some(id.clone());
        Ok(id)
    }
}

#[derive(Serialize)]
struct CurrentCategory {
    id: String,
    name: String,
}

#[derive(Serialize)]
struct AppInfo {
    version: &'static str,
    debug: bool,
    simulate_setup: bool,
    config_path: String,
    log_path: String,
    cli_path: Option<String>,
}

#[tauri::command(async)]
fn top_categories(state: State<AppState>, after: Option<String>) -> Result<CategoryPage, AppError> {
    state.cli().top_categories(after.as_deref())
}

#[tauri::command(async)]
fn search_categories(
    state: State<AppState>,
    query: String,
    after: Option<String>,
) -> Result<CategoryPage, AppError> {
    let q = query.trim();
    if q.is_empty() {
        return state.cli().top_categories(after.as_deref());
    }
    state.cli().search_categories(q, after.as_deref())
}

#[tauri::command(async)]
fn current_category(state: State<AppState>) -> Result<CurrentCategory, AppError> {
    let id = state.broadcaster_id()?;
    let (gid, name) = state.cli().current_category(&id)?;
    Ok(CurrentCategory { id: gid, name })
}

#[tauri::command(async)]
fn set_category(state: State<AppState>, id: String, name: String) -> Result<(), AppError> {
    log_info!("Setting category to {name} ({id})");
    let bid = state.broadcaster_id()?;
    let res = state.cli().set_category(&bid, &id);
    if let Err(e) = &res {
        log_error!("Set category failed [{}]: {}", e.kind, e.message);
    }
    res
}

/// Everything the Home > Stream Info tab shows.
#[tauri::command(async)]
fn stream_info(state: State<AppState>) -> Result<StreamInfo, AppError> {
    let id = state.broadcaster_id()?;
    state.cli().stream_info(&id)
}

/// Changes only the fields present in `changes`.
#[tauri::command(async)]
fn update_stream_info(state: State<AppState>, changes: StreamChanges) -> Result<(), AppError> {
    log_info!("Updating stream info: {changes:?}");
    let id = state.broadcaster_id()?;
    let res = state.cli().update_stream_info(&id, &changes);
    if let Err(e) = &res {
        log_error!("Stream info update failed [{}]: {}", e.kind, e.message);
    }
    res
}

#[tauri::command]
fn app_info(state: State<AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        debug: state.cfg.debug,
        simulate_setup: state.cfg.simulate_setup,
        config_path: state.cfg.path.display().to_string(),
        log_path: logger::log_path().map(|p| p.display().to_string()).unwrap_or_default(),
        cli_path: state.cli_path.read().unwrap().clone(),
    }
}

/// Lets the UI write to the same log file.
#[tauri::command]
fn log_from_ui(level: String, message: String) {
    let lvl = match level.as_str() {
        "error" => "ERROR",
        "warn" => "WARN",
        "debug" => "DEBUG",
        _ => "INFO",
    };
    logger::write(lvl, &format!("[ui] {message}"));
}

/// Opens a web link (FAQ links) in the default browser.
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only web links can be opened".into());
    }
    log_info!("Opening {url}");
    #[cfg(windows)]
    let r = std::process::Command::new("explorer.exe").arg(&url).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn show_debug_console() {
    unsafe {
        windows_sys::Win32::System::Console::AllocConsole();
    }
}

fn main() {
    let cfg = config::load();
    if cfg.debug {
        #[cfg(windows)]
        show_debug_console();
    }
    logger::init(cfg.debug);
    log_info!("==== Twitch Stream Manager {} starting ====", env!("CARGO_PKG_VERSION"));
    // Done after the logger starts so every path it tries ends up in the log.
    let cli_path = config::resolve_twitch_cli(&cfg.twitch_cli_path);
    log_info!(
        "config: {} | debug={} | simulate_setup={} | twitch_cli_path={} -> {} | broadcaster_id={}",
        cfg.path.display(),
        cfg.debug,
        cfg.simulate_setup,
        cfg.twitch_cli_path,
        cli_path.as_deref().unwrap_or("NOT FOUND (setup wizard will open)"),
        cfg.broadcaster_id.as_deref().unwrap_or("(auto)")
    );

    let state = AppState {
        broadcaster_id: Mutex::new(cfg.broadcaster_id.clone()),
        cli_path: RwLock::new(cli_path),
        setup: setup::SetupState::default(),
        cfg,
    };

    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            top_categories,
            search_categories,
            current_category,
            set_category,
            stream_info,
            update_stream_info,
            app_info,
            log_from_ui,
            open_url,
            setup::setup_status,
            setup::setup_install_scoop,
            setup::setup_install_cli,
            setup::setup_configure,
            setup::setup_login,
            setup::setup_cancel,
            setup::setup_test,
            setup::setup_finish,
            setup::setup_use_cli_path,
            setup::pick_folder
        ])
        .run(tauri::generate_context!());

    if let Err(e) = result {
        log_error!("App failed to start: {e}");
    }
}
