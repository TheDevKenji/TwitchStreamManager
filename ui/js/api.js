// Bridge to the Rust side. Every call to Twitch goes through here.
// When opened in a normal browser (no Tauri), a small mock is used so the UI can be previewed.

const tauri = window.__TAURI__ && window.__TAURI__.core;

async function call(cmd, args = {}) {
  if (tauri) return tauri.invoke(cmd, args);
  return mock(cmd, args);
}

export const api = {
  topCategories: (after = null) => call("top_categories", { after }),
  searchCategories: (query, after = null) => call("search_categories", { query, after }),
  currentCategory: () => call("current_category"),
  setCategory: (id, name) => call("set_category", { id, name }),
  streamInfo: () => call("stream_info"),
  /** changes: any of { title, tags, language, labels, branded_content } */
  updateStreamInfo: (changes) => call("update_stream_info", { changes }),
  appInfo: () => call("app_info"),
  openUrl: (url) => call("open_url", { url }),

  // Setup wizard
  setupStatus: (begin = false) => call("setup_status", { begin }),
  setupInstallScoop: () => call("setup_install_scoop"),
  setupInstallCli: () => call("setup_install_cli"),
  setupConfigure: (clientId, clientSecret) => call("setup_configure", { clientId, clientSecret }),
  setupLogin: (switchAccount = false) => call("setup_login", { switchAccount }),
  setupCancel: () => call("setup_cancel"),
  setupTest: () => call("setup_test"),
  setupFinish: () => call("setup_finish"),
  setupUseCliPath: (path) => call("setup_use_cli_path", { path }),
  pickFolder: () => call("pick_folder"),
};

const mockLogListeners = new Set();
/** Live output lines from setup steps: cb({ step, line }). Returns an unsubscribe function. */
export async function onSetupLog(cb) {
  const ev = window.__TAURI__ && window.__TAURI__.event;
  if (ev) return ev.listen("setup-log", (e) => cb(e.payload));
  mockLogListeners.add(cb);
  return () => mockLogListeners.delete(cb);
}
const mockLog = (step, line) => mockLogListeners.forEach((cb) => cb({ step, line }));

/** Writes to logs/app.log (and the debug console). */
export function log(level, ...parts) {
  const message = parts.map((p) => (typeof p === "string" ? p : JSON.stringify(p))).join(" ");
  (level === "error" ? console.error : console.log)(`[${level}]`, message);
  call("log_from_ui", { level, message }).catch(() => {});
}

window.addEventListener("error", (e) => log("error", `Uncaught: ${e.message} @ ${e.filename}:${e.lineno}`));
window.addEventListener("unhandledrejection", (e) => log("error", `Unhandled promise: ${e.reason && (e.reason.message || JSON.stringify(e.reason))}`));

// ---------------- browser preview mock ----------------
const MOCK_NAMES = ["Just Chatting", "Grand Theft Auto V", "Special Events", "The Quarry", "League of Legends",
  "Fall Guys", "Grand Theft Auto IV", "Art", "The Elder Scrolls Online", "VALORANT", "Minecraft",
  "Counter-Strike", "Fortnite", "Music", "Elden Ring", "Apex Legends", "Rocket League", "Dota 2",
  "The Legend of Zelda: Ocarina of Time", "Pools, Hot Tubs, and Beaches", "World of Warcraft", "Hearthstone",
  "Dead by Daylight", "Overwatch 2", "Software and Game Development", "Chess", "Rust", "Escape from Tarkov"];
let mockCurrent = { id: "509658", name: "Just Chatting" };
function mockArt(name, i) {
  const hue = (i * 47) % 360;
  const svg = `<svg xmlns='http://www.w3.org/2000/svg' width='285' height='380'><defs><linearGradient id='g' x1='0' y1='0' x2='1' y2='1'><stop offset='0' stop-color='hsl(${hue},70%,45%)'/><stop offset='1' stop-color='hsl(${(hue + 60) % 360},70%,18%)'/></linearGradient></defs><rect width='285' height='380' fill='url(#g)'/><text x='20' y='340' font-family='Segoe UI,Arial' font-weight='800' font-size='30' fill='white'>${name.slice(0, 14).replace(/&/g, "&amp;")}</text></svg>`;
  return "data:image/svg+xml;utf8," + encodeURIComponent(svg);
}
function mockList(q) {
  const all = [];
  for (let r = 0; r < 4; r++) MOCK_NAMES.forEach((n, i) => all.push({ id: String(r === 0 && i === 0 ? 509658 : r === 0 && i === 10 ? 27471 : 1000 + r * 100 + i), name: r ? `${n} ${r + 1}` : n }));
  return all.filter((c) => !q || c.name.toLowerCase().includes(q.toLowerCase()))
    .map((c, i) => ({ ...c, box_art_url: mockArt(c.name, i) }));
}
let mockInfo = { title: "Chill lofi beats and reacting to clips", tags: ["lofi", "English", "react", "commentary", "copslop", "funny", "vtuber"], language: "en", labels: ["MatureGame"], branded_content: false };
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
async function mock(cmd, args) {
  await wait(cmd === "set_category" ? 700 : 250);
  const page = (list, after) => {
    const start = Number(after || 0);
    return { items: list.slice(start, start + 40), cursor: start + 40 < list.length ? String(start + 40) : null };
  };
  switch (cmd) {
    case "top_categories": return page(mockList(""), args.after);
    case "search_categories": return page(mockList(args.query), args.after);
    case "current_category": return mockCurrent;
    case "set_category":
      if (localStorage.getItem("mockFail") === "1") throw { kind: "setup", message: "Twitch CLI not found ('twitch')" };
      mockCurrent = { id: args.id, name: args.name };
      return null;
    case "stream_info":
      if (localStorage.getItem("mockFail") === "1") throw { kind: "setup", message: "Twitch CLI not found ('twitch')" };
      return { ...mockInfo, broadcaster_id: "12345678", category: { ...mockCurrent, box_art_url: mockArt(mockCurrent.name, 0) } };
    case "update_stream_info":
      await wait(500);
      if (localStorage.getItem("mockFail") === "1") throw { kind: "api", message: "Twitch API 400: The request was rejected" };
      mockInfo = { ...mockInfo, ...args.changes };
      return null;
    case "app_info": return { version: "preview", debug: false, simulate_setup: mockSim(), config_path: "C:\\...\\config.ini", log_path: "C:\\...\\logs\\app.log", cli_path: mockSetup() === "missing" ? null : "C:\\Users\\you\\scoop\\shims\\twitch.exe" };
    default: return mockSetupCmd(cmd, args);
    case "open_url": window.open(args.url, "_blank"); return null;
    case "log_from_ui": return null;
  }
}

// Preview-only setup mock. In the browser console:
//   localStorage.mockSetup = "missing" | "incomplete" | "ok";  localStorage.mockSim = "1"
const mockSetup = () => localStorage.getItem("mockSetup") || "ok";
const mockSim = () => localStorage.getItem("mockSim") === "1";
let mockCancel = false;
async function mockSteps(step, lines, ms = 350) {
  for (const l of lines) { await wait(ms); mockLog(step, l); }
}
async function mockSetupCmd(cmd, args) {
  const s = mockSetup();
  const ok = s === "ok";
  switch (cmd) {
    case "setup_status": return {
      simulate: mockSim(), needs_setup: mockSim() || !ok, reason: s,
      scoop_path: s === "missing" ? null : "C:\\Users\\you\\scoop\\shims\\scoop.ps1",
      git_path: "C:\\Program Files\\Git\\cmd\\git.exe",
      cli_path: s === "missing" ? null : "C:\\Users\\you\\scoop\\shims\\twitch.exe",
      cli_version: s === "missing" ? null : "twitch-cli/1.1.24",
      configured: ok, client_id_hint: ok ? "abcd…wxyz" : null, logged_in: ok, has_scope: ok,
      cli_config_path: "C:\\Users\\you\\AppData\\Roaming\\twitch-cli\\.twitch-cli.env",
      login_port: 3000, scope: "channel:manage:broadcast",
    };
    case "setup_install_scoop":
      await mockSteps("scoop", ["> Pre-install checks (PowerShell)", "Checks passed: PowerShell 5, not admin, execution policy RemoteSigned, network OK.", "> Install Scoop (irm get.scoop.sh | iex)", "Initializing...", "Downloading...", "Extracting...", "Creating shim...", "Scoop was installed successfully!"]);
      return { message: "Scoop installed", path: "C:\\Users\\you\\scoop", simulated: mockSim() };
    case "setup_install_cli":
      await mockSteps("cli", ["Latest Twitch CLI in the bucket: 1.1.24", "> scoop bucket add twitch https://github.com/twitchdev/scoop-bucket.git", "The twitch bucket was added successfully.", "> scoop install twitch-cli", "Installing 'twitch-cli' (1.1.24) [64bit]", "'twitch-cli' (1.1.24) was installed successfully!"]);
      return { message: "Twitch CLI installed", path: "C:\\Users\\you\\scoop\\shims\\twitch.exe", simulated: mockSim() };
    case "setup_configure":
      await mockSteps("app", ["Checking your Client ID and Secret with Twitch…"], 600);
      if (!/^[a-z0-9]{30,31}$/i.test(args.clientId.trim())) throw { kind: "setup", message: "That doesn't look like a Client ID. It's 30 letters and numbers, shown under your app's Manage page." };
      if (args.clientSecret.trim().startsWith("bad")) throw { kind: "setup", message: "Twitch says the Client Secret is wrong. On your app's Manage page click New Secret, then paste the new one here." };
      mockLog("app", "Twitch accepted the Client ID and Secret.");
      return { message: "Client ID and Secret saved", path: null, simulated: mockSim() };
    case "setup_login":
      mockCancel = false;
      mockLog("login", '> twitch token -u -s "channel:manage:broadcast"');
      await mockSteps("login", ["Opening browser. Press Ctrl+C to cancel...", "Waiting for authorization response ..."], 300);
      for (let i = 0; i < 20; i++) { if (mockCancel) throw { kind: "cancelled", message: "Cancelled" }; await wait(250); }
      mockLog("login", "Successfully generated User Access Token.");
      return { message: "Logged in", path: null, simulated: mockSim() };
    case "setup_cancel": mockCancel = true; return null;
    case "setup_test":
      await mockSteps("test", ["> twitch api get users"], 600);
      return { id: "12345678", login: "yourchannel", display_name: "YourChannel", profile_image_url: "" };
    case "setup_finish": return null;
    case "setup_use_cli_path":
      await wait(500);
      if (!args.path.toLowerCase().includes("twitch") && !args.path.toLowerCase().includes("scoop")) throw { kind: "setup", message: "No twitch.exe in that folder. Choose the folder that has twitch.exe in it (for Scoop that's usually C:\\Users\\<you>\\scoop\\shims)." };
      return { message: "Using twitch-cli/1.1.24", path: args.path + "\\twitch.exe", simulated: mockSim() };
    case "pick_folder": return "C:\\Users\\you\\scoop\\shims";
  }
}
