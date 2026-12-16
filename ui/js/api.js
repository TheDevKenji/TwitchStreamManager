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
  appInfo: () => call("app_info"),
  openUrl: (url) => call("open_url", { url }),
};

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
    case "app_info": return { version: "preview", debug: false, config_path: "C:\\...\\config.ini", log_path: "C:\\...\\logs\\app.log" };
    case "open_url": window.open(args.url, "_blank"); return null;
    case "log_from_ui": return null;
  }
}
