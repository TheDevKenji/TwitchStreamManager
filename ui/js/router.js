// Page registry for the main sidebar.
//
// Add a page:
//   registerPage({
//     id: "stats", label: "Stats", icon: icons.home,
//     position: "top" | "bottom",   // top group, or pinned to the bottom of the sidebar
//     disabled: false,              // greyed out and unclickable when true
//     render(container) { ... },    // called once, the first time the page is shown
//     onShow(params) { ... },       // optional, called every time it's shown
//   });
// Go to a page:  navigate("faq", { section: "twitch-cli" })

import { log } from "./api.js";

const pages = new Map();
let activeId = null;

export function registerPage(page) {
  const p = { position: "top", disabled: false, ...page, mounted: false };
  pages.set(p.id, p);

  const btn = document.createElement("button");
  btn.className = "nav-btn";
  btn.innerHTML = p.icon;
  btn.dataset.tip = p.disabled ? `${p.label} (coming soon)` : p.label;
  btn.setAttribute("aria-label", p.label);
  btn.disabled = !!p.disabled;
  btn.addEventListener("click", () => navigate(p.id));
  p.button = btn;
  document.getElementById(p.position === "bottom" ? "sidebar-bottom" : "sidebar-top").append(btn);

  const el = document.createElement("section");
  el.className = "page";
  el.dataset.page = p.id;
  document.getElementById("content").append(el);
  p.el = el;
  return p;
}

/** Enable/disable a page later, e.g. setPageEnabled("home", true). */
export function setPageEnabled(id, enabled) {
  const p = pages.get(id);
  if (!p) return;
  p.disabled = !enabled;
  p.button.disabled = !enabled;
  p.button.dataset.tip = enabled ? p.label : `${p.label} (coming soon)`;
}

export function navigate(id, params = {}) {
  const p = pages.get(id);
  if (!p) return log("warn", `navigate: unknown page ${id}`);
  if (p.disabled && !params.force) return;
  if (!p.mounted) {
    p.render(p.el);
    p.mounted = true;
  }
  for (const other of pages.values()) {
    other.el.classList.toggle("visible", other === p);
    other.button.classList.toggle("active", other === p);
  }
  activeId = id;
  if (p.onShow) p.onShow(params);
  log("debug", `page -> ${id}`);
}

export const currentPage = () => activeId;
