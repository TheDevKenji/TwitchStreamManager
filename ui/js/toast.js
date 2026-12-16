import { icons } from "./icons.js";

const host = () => document.getElementById("toast-host");
let current = null;
let hideTimer = null;

/**
 * Slide-up popup at the bottom of the window.
 * showToast({ type: "error" | "success", text, action?: { label, onClick }, duration? })
 */
export function showToast({ type = "success", text, action = null, duration = type === "error" ? 7000 : 3500 }) {
  dismiss(true);
  const el = document.createElement("div");
  el.className = `toast ${type}`;
  el.setAttribute("role", type === "error" ? "alert" : "status");
  el.innerHTML = `${type === "error" ? icons.alert : icons.check}<span class="msg"></span><button class="close" aria-label="Close">×</button>`;
  el.querySelector(".msg").textContent = text + (action ? " " : "");
  if (action) {
    const a = document.createElement("button");
    a.className = "action";
    a.textContent = action.label;
    a.addEventListener("click", () => { dismiss(); action.onClick(); });
    const wrap = document.createElement("span");
    wrap.append("(", a, ")");
    el.querySelector(".msg").append(wrap);
  }
  el.querySelector(".close").addEventListener("click", () => dismiss());
  el.addEventListener("mouseenter", () => clearTimeout(hideTimer));
  el.addEventListener("mouseleave", () => { hideTimer = setTimeout(dismiss, 2500); });
  host().append(el);
  current = el;
  requestAnimationFrame(() => requestAnimationFrame(() => el.classList.add("show")));
  hideTimer = setTimeout(dismiss, duration);
}

export function dismiss(instant = false) {
  clearTimeout(hideTimer);
  const el = current;
  current = null;
  if (!el) return;
  if (instant) return el.remove();
  el.classList.remove("show");
  setTimeout(() => el.remove(), 350);
}
