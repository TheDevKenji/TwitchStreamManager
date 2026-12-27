//! Everything that talks to Twitch goes through the Twitch CLI (`twitch api ...`),
//! so this app never sees or stores your client secret or tokens.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};


const CLI_TIMEOUT: Duration = Duration::from_secs(25);
/// Size we ask Twitch for. Twitch's own browse page uses 285x380.
const BOX_ART_SIZE: &str = "285x380";

/// Error sent to the UI. `kind` is "setup" when the Twitch CLI is missing,
/// not configured, or not logged in; "api" for anything else.
#[derive(Debug, Clone, Serialize)]
pub struct AppError {
    pub kind: &'static str,
    pub message: String,
}

impl AppError {
    pub fn setup(msg: impl Into<String>) -> Self {
        Self { kind: "setup", message: msg.into() }
    }
    pub fn api(msg: impl Into<String>) -> Self {
        Self { kind: "api", message: msg.into() }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub box_art_url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CategoryPage {
    pub items: Vec<Category>,
    pub cursor: Option<String>,
}

pub struct TwitchCli {
    pub exe: String,
    /// Use this CLI config file instead of the normal one (used by the simulated setup,
    /// so your real Twitch CLI login is never touched).
    pub config: Option<std::path::PathBuf>,
}

/// A Command that never shows a console window on Windows.
pub fn hidden_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[derive(Debug, Clone, Serialize)]
pub struct TwitchUser {
    pub id: String,
    pub login: String,
    pub display_name: String,
    pub profile_image_url: String,
}

/// Content classification labels a streamer can switch on and off.
/// "MatureGame" also exists, but Twitch sets that one itself from the category.
const EDITABLE_LABELS: [&str; 6] = [
    "SexualThemes",
    "DrugsIntoxication",
    "ViolentGraphic",
    "Gambling",
    "ProfanityVulgarity",
    "DebatedSocialIssuesAndPolitics",
];

/// The channel's current stream info.
#[derive(Debug, Clone, Serialize)]
pub struct StreamInfo {
    pub broadcaster_id: String,
    pub title: String,
    /// None when no category is set.
    pub category: Option<Category>,
    pub tags: Vec<String>,
    pub language: String,
    pub labels: Vec<String>,
    pub branded_content: bool,
}

/// Changes to send to Twitch. Fields left as None are not touched.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct StreamChanges {
    pub title: Option<String>,
    pub tags: Option<Vec<String>>,
    pub language: Option<String>,
    /// The full set of labels that should be on; every other editable label is turned off.
    pub labels: Option<Vec<String>>,
    pub branded_content: Option<bool>,
}

impl StreamChanges {
    /// Body for PATCH channels.
    fn body(&self) -> Value {
        let mut body = serde_json::Map::new();
        if let Some(t) = &self.title {
            body.insert("title".into(), json!(t.trim()));
        }
        if let Some(t) = &self.tags {
            body.insert("tags".into(), json!(t));
        }
        if let Some(l) = &self.language {
            body.insert("broadcaster_language".into(), json!(l));
        }
        if let Some(on) = &self.labels {
            let labels: Vec<Value> = EDITABLE_LABELS
                .iter()
                .map(|id| json!({ "id": id, "is_enabled": on.iter().any(|l| l == id) }))
                .collect();
            body.insert("content_classification_labels".into(), json!(labels));
        }
        if let Some(b) = self.branded_content {
            body.insert("is_branded_content".into(), json!(b));
        }
        Value::Object(body)
    }

    /// True if everything that was changed now shows up in `now`.
    fn applied_in(&self, now: &StreamInfo) -> bool {
        fn set(v: &[String]) -> BTreeSet<String> {
            v.iter().map(|s| s.to_lowercase()).collect()
        }
        let editable = |v: &[String]| -> BTreeSet<String> {
            v.iter().filter(|l| EDITABLE_LABELS.contains(&l.as_str())).cloned().collect()
        };
        self.title.as_ref().is_none_or(|t| t.trim() == now.title.trim())
            && self.tags.as_ref().is_none_or(|t| set(t) == set(&now.tags))
            && self.language.as_ref().is_none_or(|l| *l == now.language)
            && self.labels.as_ref().is_none_or(|l| editable(l) == editable(&now.labels))
            && self.branded_content.is_none_or(|b| b == now.branded_content)
    }
}

/// Reads a GET channels reply. The category has no picture yet.
fn parse_stream_info(v: &Value) -> Result<StreamInfo, AppError> {
    let ch = &v["data"][0];
    if !ch.is_object() {
        return Err(AppError::api("Twitch didn't return any info for your channel"));
    }
    let text = |k: &str| ch[k].as_str().unwrap_or_default().to_string();
    let list = |k: &str| -> Vec<String> {
        ch[k].as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default()
    };
    let game_id = text("game_id");
    let category = (!game_id.is_empty() && game_id != "0").then(|| Category {
        id: game_id,
        name: text("game_name"),
        box_art_url: String::new(),
    });
    Ok(StreamInfo {
        broadcaster_id: text("broadcaster_id"),
        title: text("title"),
        category,
        tags: list("tags"),
        language: text("broadcaster_language"),
        labels: list("content_classification_labels"),
        branded_content: ch["is_branded_content"].as_bool().unwrap_or(false),
    })
}

impl TwitchCli {
    pub fn new(exe: impl Into<String>) -> Self {
        Self { exe: exe.into(), config: None }
    }

    /// Full argument list, with `--config` added when a sandbox config is used.
    pub fn full_args(&self, args: &[String]) -> Vec<String> {
        let mut all = args.to_vec();
        if let Some(c) = &self.config {
            all.push("--config".into());
            all.push(c.display().to_string());
        }
        all
    }

    /// Runs `twitch <args>` with no console window and returns the parsed JSON
    /// body (None for an empty reply, e.g. 204 No Content).
    pub fn run(&self, args: &[String]) -> Result<Option<Value>, AppError> {
        let args = self.full_args(args);
        log_debug!("twitch {}", args.join(" "));
        let mut cmd = hidden_command(&self.exe);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| {
            log_error!("Could not start Twitch CLI '{}': {e}", self.exe);
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::setup(format!("Twitch CLI not found ('{}')", self.exe))
            } else if matches!(e.raw_os_error(), Some(225) | Some(1260) | Some(4551)) {
                // 225 = virus detected, 1260 = blocked by policy, 4551 = Smart App Control / WDAC
                AppError::setup(format!(
                    "Windows blocked the Twitch CLI from starting (antivirus or Smart App Control): {}",
                    self.exe
                ))
            } else {
                AppError::setup(format!("Could not start Twitch CLI: {e}"))
            }
        })?;

        // Read both pipes on threads so a chatty process can't block.
        let mut so = child.stdout.take().unwrap();
        let mut se = child.stderr.take().unwrap();
        let t_out = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = so.read_to_string(&mut s);
            s
        });
        let t_err = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = se.read_to_string(&mut s);
            s
        });

        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) if start.elapsed() > CLI_TIMEOUT => {
                    let _ = child.kill();
                    log_error!("Twitch CLI timed out after {:?}", CLI_TIMEOUT);
                    return Err(AppError::api("Twitch CLI timed out"));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(30)),
                Err(e) => return Err(AppError::api(format!("Twitch CLI failed: {e}"))),
            }
        };
        let stdout = t_out.join().unwrap_or_default();
        let stderr = t_err.join().unwrap_or_default();
        log_debug!(
            "exit={:?} stdout={} bytes stderr={}",
            status.code(),
            stdout.len(),
            stderr.trim()
        );

        interpret(status.success(), &stdout, &stderr)
    }

    pub fn get(&self, endpoint: &str, query: &[(&str, &str)]) -> Result<Value, AppError> {
        let mut args = vec!["api".to_string(), "get".to_string(), endpoint.to_string()];
        for (k, v) in query {
            args.push("-q".into());
            args.push(format!("{k}={v}"));
        }
        self.run(&args)?
            .ok_or_else(|| AppError::api(format!("Empty reply from Twitch for {endpoint}")))
    }

    pub fn top_categories(&self, after: Option<&str>) -> Result<CategoryPage, AppError> {
        let mut q = vec![("first", "100")];
        if let Some(a) = after {
            q.push(("after", a));
        }
        Ok(parse_page(&self.get("games/top", &q)?))
    }

    pub fn search_categories(&self, query: &str, after: Option<&str>) -> Result<CategoryPage, AppError> {
        let mut q = vec![("query", query), ("first", "100")];
        if let Some(a) = after {
            q.push(("after", a));
        }
        Ok(parse_page(&self.get("search/categories", &q)?))
    }

    /// ID of the account the Twitch CLI is logged in as.
    pub fn own_user_id(&self) -> Result<String, AppError> {
        Ok(self.own_user()?.id)
    }

    /// The account the Twitch CLI is logged in as.
    pub fn own_user(&self) -> Result<TwitchUser, AppError> {
        let v = self.get("users", &[])?;
        let u = &v["data"][0];
        let s = |k: &str| u[k].as_str().unwrap_or_default().to_string();
        if s("id").is_empty() {
            return Err(AppError::setup(
                "Couldn't read your channel ID. Log in with a user token (Settings > Redo Setup Wizard)",
            ));
        }
        Ok(TwitchUser {
            id: s("id"),
            login: s("login"),
            display_name: s("display_name"),
            profile_image_url: s("profile_image_url"),
        })
    }

    /// Returns (game_id, game_name) currently set on the channel.
    pub fn current_category(&self, broadcaster_id: &str) -> Result<(String, String), AppError> {
        let v = self.get("channels", &[("broadcaster_id", broadcaster_id)])?;
        let ch = &v["data"][0];
        Ok((
            ch["game_id"].as_str().unwrap_or_default().to_string(),
            ch["game_name"].as_str().unwrap_or_default().to_string(),
        ))
    }

    fn channel_info(&self, broadcaster_id: &str) -> Result<StreamInfo, AppError> {
        parse_stream_info(&self.get("channels", &[("broadcaster_id", broadcaster_id)])?)
    }

    /// Current stream info, including the category picture.
    pub fn stream_info(&self, broadcaster_id: &str) -> Result<StreamInfo, AppError> {
        let mut info = self.channel_info(broadcaster_id)?;
        if let Some(cat) = info.category.as_mut() {
            // The picture is a nice-to-have, so a failure here doesn't hide everything else.
            match self.get("games", &[("id", &cat.id)]) {
                Ok(v) => {
                    if let Some(c) = parse_page(&v).items.into_iter().next() {
                        cat.box_art_url = c.box_art_url;
                    }
                }
                Err(e) => log_warn!("Couldn't get the category picture: {}", e.message),
            }
        }
        Ok(info)
    }

    pub fn update_stream_info(&self, broadcaster_id: &str, changes: &StreamChanges) -> Result<(), AppError> {
        let body = changes.body();
        if body.as_object().is_some_and(|b| b.is_empty()) {
            return Ok(());
        }
        self.patch_channel(broadcaster_id, &body)?;
        // Double-check it actually changed. Twitch can take a moment to show the new values.
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(700));
            }
            let now = self.channel_info(broadcaster_id)?;
            if changes.applied_in(&now) {
                log_info!("Stream info updated");
                return Ok(());
            }
            log_warn!("Check {} after PATCH: Twitch still reports {now:?}", attempt + 1);
        }
        Err(AppError::api("Twitch accepted the change but still shows the old value"))
    }

    fn patch_channel(&self, broadcaster_id: &str, body: &Value) -> Result<(), AppError> {
        let args: Vec<String> = vec![
            "api".into(),
            "patch".into(),
            "channels".into(),
            "-q".into(),
            format!("broadcaster_id={broadcaster_id}"),
            "-b".into(),
            body.to_string(),
        ];
        self.run(&args).map(|_| ())
    }

    pub fn set_category(&self, broadcaster_id: &str, game_id: &str) -> Result<(), AppError> {
        self.patch_channel(broadcaster_id, &json!({ "game_id": game_id }))?;
        // Double-check it actually changed (PATCH returns no body on success).
        let (now_id, now_name) = self.current_category(broadcaster_id)?;
        if now_id == game_id {
            log_info!("Category is now {now_name} ({now_id})");
            Ok(())
        } else {
            log_warn!("Category check after PATCH: expected {game_id}, Twitch reports {now_id}");
            Err(AppError::api("Twitch didn't apply the change"))
        }
    }
}

/// Turns the CLI's output into JSON or a classified error.
pub fn interpret(success: bool, stdout: &str, stderr: &str) -> Result<Option<Value>, AppError> {
    if let Some(v) = first_json(stdout) {
        // Twitch error bodies look like {"error":"Unauthorized","status":401,"message":"..."}
        if let Some(status) = v.get("status").and_then(Value::as_u64) {
            if status >= 400 {
                let msg = v["message"].as_str().unwrap_or("").to_string();
                let err = v["error"].as_str().unwrap_or("Error");
                log_error!("Twitch API {status} {err}: {msg}");
                return Err(if status == 401 || status == 403 {
                    AppError::setup(format!("{err}: {msg}"))
                } else {
                    AppError::api(format!("Twitch API {status}: {msg}"))
                });
            }
        }
        return Ok(Some(v));
    }

    let text = format!("{} {}", stdout.trim(), stderr.trim()).trim().to_string();
    // For replies with no body (PATCH channels gives 204 No Content) the CLI prints
    // "Endpoint responded with status 204" and exits with code 1. 2xx = success.
    if let Some(code) = responded_status(&text) {
        if (200..300).contains(&code) {
            log_debug!("Twitch replied {code} with no body (success)");
            return Ok(None);
        }
        log_error!("Twitch CLI error: {text}");
        return Err(if code == 401 || code == 403 {
            AppError::setup(text)
        } else {
            AppError::api(format!("Twitch API {code}"))
        });
    }
    if success && text.is_empty() {
        return Ok(None);
    }
    if success && !text.to_lowercase().contains("error") {
        log_warn!("Twitch CLI printed non-JSON output: {text}");
        return Ok(None);
    }
    log_error!("Twitch CLI error: {text}");
    let lower = text.to_lowercase();
    let network = ["dial tcp", "no such host", "timeout", "connection refused", "network"];
    if network.iter().any(|n| lower.contains(n)) {
        Err(AppError::api(format!("Network problem: {text}")))
    } else {
        Err(AppError::setup(text))
    }
}

/// Reads the code from "... responded with status 204".
fn responded_status(text: &str) -> Option<u16> {
    let lower = text.to_lowercase();
    let idx = lower.find("responded with status")? + "responded with status".len();
    let digits: String = lower[idx..].trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn first_json(s: &str) -> Option<Value> {
    let start = s.find('{')?;
    let mut it = serde_json::Deserializer::from_str(&s[start..]).into_iter::<Value>();
    it.next()?.ok()
}

fn sized_box_art(url: &str) -> String {
    let url = url.replace("{width}x{height}", BOX_ART_SIZE);
    // Search results come back pre-sized (e.g. -52x72.jpg); swap in a bigger size.
    if let Some(dash) = url.rfind('-') {
        if let Some(dot) = url[dash..].find('.') {
            let size = &url[dash + 1..dash + dot];
            if size.split('x').count() == 2 && size.split('x').all(|p| p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty()) {
                return format!("{}-{}{}", &url[..dash], BOX_ART_SIZE, &url[dash + dot..]);
            }
        }
    }
    url
}

pub fn parse_page(v: &Value) -> CategoryPage {
    let items = v["data"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|g| {
                    Some(Category {
                        id: g["id"].as_str()?.to_string(),
                        name: g["name"].as_str()?.to_string(),
                        box_art_url: sized_box_art(g["box_art_url"].as_str().unwrap_or("")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let cursor = v["pagination"]["cursor"].as_str().filter(|c| !c.is_empty()).map(str::to_string);
    CategoryPage { items, cursor }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_art_sizes() {
        assert_eq!(
            sized_box_art("https://static-cdn.jtvnw.net/ttv-boxart/27471_IGDB-{width}x{height}.jpg"),
            "https://static-cdn.jtvnw.net/ttv-boxart/27471_IGDB-285x380.jpg"
        );
        assert_eq!(
            sized_box_art("https://static-cdn.jtvnw.net/ttv-boxart/509658-52x72.jpg"),
            "https://static-cdn.jtvnw.net/ttv-boxart/509658-285x380.jpg"
        );
    }

    #[test]
    fn stream_info_parse_and_changes() {
        let v: Value = serde_json::from_str(
            r#"{"data":[{"broadcaster_id":"1","broadcaster_language":"en","game_id":"509658","game_name":"Just Chatting",
            "title":"Hi \"there\" 🎮","tags":["English","lofi"],"content_classification_labels":["Gambling","MatureGame"],
            "is_branded_content":false}]}"#,
        )
        .unwrap();
        let info = parse_stream_info(&v).unwrap();
        assert_eq!(info.category.as_ref().unwrap().name, "Just Chatting");
        assert_eq!(info.tags, ["English", "lofi"]);

        // Only the changed field is sent.
        let c = StreamChanges { title: Some(" New ".into()), ..Default::default() };
        assert_eq!(c.body(), json!({ "title": "New" }));
        assert!(!c.applied_in(&info));

        // Clearing tags sends an empty list, not nothing.
        let c = StreamChanges { tags: Some(vec![]), ..Default::default() };
        assert_eq!(c.body(), json!({ "tags": [] }));

        // Every editable label is sent on or off; MatureGame never is.
        let c = StreamChanges { labels: Some(vec!["Gambling".into(), "MatureGame".into()]), ..Default::default() };
        let body = c.body();
        let sent = body["content_classification_labels"].as_array().unwrap();
        assert_eq!(sent.len(), 6);
        assert!(sent.iter().all(|l| l["is_enabled"] == json!(l["id"] == "Gambling")));
        assert!(c.applied_in(&info));

        // Twitch may change the order or capitals of tags.
        let c = StreamChanges { tags: Some(vec!["Lofi".into(), "english".into()]), ..Default::default() };
        assert!(c.applied_in(&info));

        let none: Value = serde_json::from_str(r#"{"data":[{"game_id":"","tags":null}]}"#).unwrap();
        let info = parse_stream_info(&none).unwrap();
        assert!(info.category.is_none() && info.tags.is_empty());
        assert!(parse_stream_info(&json!({ "data": [] })).is_err());
    }

    #[test]
    fn parses_page_and_errors() {
        let out = r#"{"data":[{"id":"1","name":"A","box_art_url":"x-{width}x{height}.jpg"}],"pagination":{"cursor":"abc"}}"#;
        let p = parse_page(&interpret(true, out, "").unwrap().unwrap());
        assert_eq!(p.items.len(), 1);
        assert_eq!(p.cursor.as_deref(), Some("abc"));

        let e = interpret(true, r#"{"error":"Unauthorized","status":401,"message":"Invalid OAuth token"}"#, "").unwrap_err();
        assert_eq!(e.kind, "setup");
        let e = interpret(true, r#"{"error":"Bad Request","status":400,"message":"x"}"#, "").unwrap_err();
        assert_eq!(e.kind, "api");
        assert!(interpret(true, "", "").unwrap().is_none());
        // Real output from the Twitch CLI after a successful PATCH (exit code 1!)
        assert!(interpret(false, "Endpoint responded with status 204\n", "").unwrap().is_none());
        assert_eq!(interpret(false, "Endpoint responded with status 401", "").unwrap_err().kind, "setup");
        assert_eq!(interpret(false, "Endpoint responded with status 500", "").unwrap_err().kind, "api");
        let e = interpret(false, "", "Error: Client ID not set, please run twitch configure").unwrap_err();
        assert_eq!(e.kind, "setup");
    }
}
