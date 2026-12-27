// Home page: a row of sub-tabs across the top.
//
// Add a sub-tab:
//   registerHomeTab({ id: "chat", title: "Chat", render(el) { ... }, onShow() { ... } });
// Open one directly:  navigate("home", { tab: "chat" })

import { icons } from "../icons.js";

const tabs = [];
let ui = null;
let activeTab = null;

export function registerHomeTab(tab) {
  const t = { ...tab, el: null, button: null };
  tabs.push(t);
  if (ui) addTab(t);
}

export const homePage = {
  id: "home",
  label: "Home",
  icon: icons.home,
  position: "top",
  render(root) {
    root.innerHTML = `
      <div class="home">
        <div class="home-tabs" role="tablist"></div>
        <div class="home-body"></div>
      </div>`;
    ui = { tabs: root.querySelector(".home-tabs"), body: root.querySelector(".home-body") };
    tabs.forEach(addTab);
  },
  onShow(params = {}) {
    showTab(params.tab || activeTab || (tabs[0] && tabs[0].id));
  },
};

function addTab(t) {
  t.button = document.createElement("button");
  t.button.className = "home-tab";
  t.button.setAttribute("role", "tab");
  t.button.textContent = t.title;
  t.button.addEventListener("click", () => showTab(t.id));
  ui.tabs.append(t.button);
}

function showTab(id) {
  const t = tabs.find((x) => x.id === id);
  if (!t) return;
  activeTab = id;
  if (!t.el) {
    t.el = document.createElement("div");
    t.el.className = "scroll";
    ui.body.append(t.el);
    t.render(t.el);
  }
  for (const other of tabs) {
    if (other.el) other.el.hidden = other !== t;
    other.button.classList.toggle("active", other === t);
    other.button.setAttribute("aria-selected", String(other === t));
  }
  if (t.onShow) t.onShow();
}
