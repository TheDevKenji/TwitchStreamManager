// FAQ page with its own inner sidebar of sections.
//
// Add a section (from any module, before or after the page is first opened):
//   registerFaqSection({ id: "obs", title: "OBS Tips", render(el) { el.innerHTML = "..."; } });
// Open a section directly:  navigate("faq", { section: "obs" })

import { icons } from "../icons.js";

const sections = [];
let ui = null;
let activeSection = null;

export function registerFaqSection(section) {
  sections.push(section);
  if (ui) addTab(section);
}

export const faqPage = {
  id: "faq",
  label: "FAQ & Help",
  icon: icons.faq,
  position: "bottom",
  render(root) {
    root.innerHTML = `
      <div class="faq">
        <aside class="faq-nav"><h2>FAQ</h2><div id="faq-tabs"></div></aside>
        <div class="faq-body" id="faq-body"></div>
      </div>`;
    ui = { tabs: root.querySelector("#faq-tabs"), body: root.querySelector("#faq-body") };
    sections.forEach(addTab);
  },
  onShow(params = {}) {
    showSection(params.section || activeSection || (sections[0] && sections[0].id));
  },
};

function addTab(section) {
  const b = document.createElement("button");
  b.className = "faq-tab";
  b.textContent = section.title;
  b.dataset.id = section.id;
  b.addEventListener("click", () => showSection(section.id));
  ui.tabs.append(b);
}

function showSection(id) {
  const s = sections.find((x) => x.id === id);
  if (!s || !ui) return;
  activeSection = id;
  ui.tabs.querySelectorAll(".faq-tab").forEach((t) => t.classList.toggle("active", t.dataset.id === id));
  ui.body.innerHTML = "";
  const el = document.createElement("div");
  ui.body.append(el);
  s.render(el);
  ui.body.scrollTop = 0;
}
