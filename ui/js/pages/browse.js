// Main page: searchable, infinitely scrolling grid of Twitch categories.
import { api, log } from "../api.js";
import { icons } from "../icons.js";
import { showToast } from "../toast.js";
import { navigate } from "../router.js";
import { openWizard } from "../setup/wizard.js";

const SEARCH_DELAY_MS = 300;

export const browsePage = {
  id: "browse",
  label: "Browse categories",
  icon: icons.search,
  position: "top",
  render,
  onShow(params = {}) {
    if (params.reload && els.grid) { refreshCurrent(); startSearch(state.query); }
    const input = document.querySelector("#browse-search");
    if (input) setTimeout(() => input.focus(), 0);
  },
};

const state = {
  query: "",
  cursor: null,
  loading: false,
  done: false,
  requestId: 0,
  currentId: null,
  seen: new Set(),
  busy: false,
};

let els = {};

function render(root) {
  root.innerHTML = `
    <div class="scroll" id="browse-scroll">
      <div class="browse">
        <h1>Browse</h1>
        <div class="current-row" id="current-row"></div>
        <div class="toolbar">
          <label for="browse-search">Search</label>
          <div class="search" id="search-wrap">
            ${icons.search}
            <input id="browse-search" type="text" placeholder="Search categories" autocomplete="off" spellcheck="false" />
            <button class="clear" id="search-clear" title="Clear">×</button>
          </div>
          <span class="result-label" id="result-label"></span>
        </div>
        <div class="grid" id="grid"></div>
        <div class="load-more" id="load-more"></div>
        <div class="sentinel" id="sentinel"></div>
      </div>
    </div>`;

  els = {
    scroll: root.querySelector("#browse-scroll"),
    grid: root.querySelector("#grid"),
    input: root.querySelector("#browse-search"),
    wrap: root.querySelector("#search-wrap"),
    clear: root.querySelector("#search-clear"),
    label: root.querySelector("#result-label"),
    loadMore: root.querySelector("#load-more"),
    sentinel: root.querySelector("#sentinel"),
    current: root.querySelector("#current-row"),
  };

  let timer = null;
  els.input.addEventListener("input", () => {
    els.wrap.classList.toggle("has-text", els.input.value.length > 0);
    clearTimeout(timer);
    timer = setTimeout(() => startSearch(els.input.value), SEARCH_DELAY_MS);
  });
  els.input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") { clearTimeout(timer); startSearch(els.input.value); }
    if (e.key === "Escape") { els.input.value = ""; els.wrap.classList.remove("has-text"); clearTimeout(timer); startSearch(""); }
  });
  els.clear.addEventListener("click", () => {
    els.input.value = "";
    els.wrap.classList.remove("has-text");
    els.input.focus();
    startSearch("");
  });

  new IntersectionObserver(
    (entries) => { if (entries.some((e) => e.isIntersecting)) loadNext(); },
    { root: els.scroll, rootMargin: "600px" }
  ).observe(els.sentinel);

  refreshCurrent();
  startSearch("");
}

async function refreshCurrent() {
  try {
    const cur = await api.currentCategory();
    state.currentId = cur.id;
    els.current.innerHTML = cur.name
      ? `Current category <span class="current-pill"><span class="dot"></span><span></span></span>`
      : "";
    if (cur.name) els.current.querySelector(".current-pill span:last-child").textContent = cur.name;
    markCurrent();
  } catch (e) {
    log("warn", "current category unavailable", e);
    els.current.textContent = "";
  }
}

function markCurrent() {
  els.grid.querySelectorAll(".card[data-id]").forEach((c) => {
    const isCur = c.dataset.id === state.currentId;
    const badge = c.querySelector(".badge-current");
    if (isCur && !badge) {
      const b = document.createElement("span");
      b.className = "badge-current";
      b.textContent = "Current";
      c.querySelector(".card-art-wrap").append(b);
    } else if (!isCur && badge) badge.remove();
  });
}

function startSearch(query) {
  state.query = query.trim();
  state.cursor = null;
  state.done = false;
  state.loading = false;
  state.seen.clear();
  state.requestId++;
  els.grid.innerHTML = "";
  els.scroll.scrollTop = 0;
  els.label.textContent = state.query ? `Results for “${state.query}”` : "Top categories right now";
  loadNext();
}

function skeletons(n) {
  const frag = document.createDocumentFragment();
  for (let i = 0; i < n; i++) {
    const d = document.createElement("div");
    d.className = "card skeleton";
    d.innerHTML = `<div class="card-art-wrap"><div class="card-art"></div></div><div class="card-title"></div>`;
    frag.append(d);
  }
  return frag;
}

async function loadNext() {
  if (state.loading || state.done) return;
  state.loading = true;
  const myId = state.requestId;
  const first = state.cursor === null;
  if (first) els.grid.append(skeletons(18));
  else els.loadMore.textContent = "Loading more…";

  try {
    const page = state.query
      ? await api.searchCategories(state.query, state.cursor)
      : await api.topCategories(state.cursor);
    if (myId !== state.requestId) return; // a newer search started

    els.grid.querySelectorAll(".skeleton").forEach((s) => s.remove());
    const fresh = page.items.filter((c) => !state.seen.has(c.id));
    fresh.forEach((c) => state.seen.add(c.id));
    els.grid.append(...fresh.map(makeCard));
    markCurrent();

    state.cursor = page.cursor;
    state.done = !page.cursor || page.items.length === 0;
    els.loadMore.textContent = "";
    if (state.seen.size === 0) showEmpty(state.query ? `No categories match “${state.query}”.` : "No categories found.");
    log("debug", `loaded ${fresh.length} categories (query="${state.query}")`);
  } catch (err) {
    if (myId !== state.requestId) return;
    log("error", "loading categories failed", err);
    els.grid.querySelectorAll(".skeleton").forEach((s) => s.remove());
    els.loadMore.textContent = "";
    state.done = true;
    if (state.seen.size === 0) showLoadError(err);
    else showErrorToast(err, "Couldn't load more categories");
  } finally {
    if (myId === state.requestId) state.loading = false;
  }

  // If the first page doesn't fill the window, keep loading.
  if (myId === state.requestId && !state.done && els.scroll.scrollHeight <= els.scroll.clientHeight + 600) loadNext();
}

function showEmpty(text) {
  els.grid.innerHTML = `<div class="empty"><h3>Nothing here</h3><div></div></div>`;
  els.grid.querySelector(".empty div").textContent = text;
}

function showLoadError(err) {
  const setup = err && err.kind === "setup";
  els.grid.innerHTML = `
    <div class="empty">
      <h3>${setup ? "Missing Twitch-Cli or Incomplete Setup" : "Couldn't load categories"}</h3>
      <div class="detail"></div>
      <div>
        ${setup ? `<button class="btn primary" data-act="wizard">Open Setup Wizard</button><button class="btn" data-act="faq">Learn More</button>` : ""}
        <button class="btn" data-act="retry">Try again</button>
      </div>
    </div>`;
  els.grid.querySelector(".detail").textContent = (err && err.message) || String(err);
  els.grid.querySelector('[data-act="retry"]').addEventListener("click", () => { refreshCurrent(); startSearch(state.query); });
  const faq = els.grid.querySelector('[data-act="faq"]');
  if (faq) faq.addEventListener("click", () => navigate("faq", { section: "twitch-cli" }));
  const wiz = els.grid.querySelector('[data-act="wizard"]');
  if (wiz) wiz.addEventListener("click", () => openWizard());
}

function makeCard(cat) {
  const card = document.createElement("div");
  card.className = "card";
  card.dataset.id = cat.id;
  card.innerHTML = `
    <div class="card-art-wrap">
      <div class="card-art"><img alt="" loading="lazy" draggable="false" /></div>
      <button class="set-btn">Set Category</button>
    </div>
    <div class="card-title"></div>`;
  const img = card.querySelector("img");
  img.addEventListener("load", () => img.classList.add("loaded"));
  img.src = cat.box_art_url;
  img.alt = cat.name;
  card.querySelector(".card-title").textContent = cat.name;
  card.querySelector(".card-title").title = cat.name;
  card.querySelector(".set-btn").addEventListener("click", () => setCategory(cat, card));
  return card;
}

async function setCategory(cat, card) {
  if (state.busy) return;
  state.busy = true;
  const btn = card.querySelector(".set-btn");
  const label = btn.innerHTML;
  card.classList.add("busy");
  btn.disabled = true;
  btn.innerHTML = `<span class="spinner"></span>Setting…`;
  log("info", `user picked ${cat.name} (${cat.id})`);
  try {
    await api.setCategory(cat.id, cat.name);
    state.currentId = cat.id;
    els.current.innerHTML = `Current category <span class="current-pill"><span class="dot"></span><span></span></span>`;
    els.current.querySelector(".current-pill span:last-child").textContent = cat.name;
    markCurrent();
    showToast({ type: "success", text: "Category Change Successful" });
  } catch (err) {
    log("error", "set category failed", err);
    showErrorToast(err, "Category change failed");
  } finally {
    btn.innerHTML = label;
    btn.disabled = false;
    card.classList.remove("busy");
    state.busy = false;
  }
}

function showErrorToast(err, fallbackText) {
  if (err && err.kind === "setup") {
    showToast({
      type: "error",
      text: "Missing Twitch-Cli or Incomplete Setup",
      action: { label: "Open Setup Wizard", onClick: () => openWizard() },
    });
  } else {
    const detail = err && err.message ? `: ${err.message}` : "";
    showToast({ type: "error", text: `${fallbackText}${detail}` });
  }
}
