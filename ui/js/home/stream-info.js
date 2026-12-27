// Home > Stream Info: title, category, tags, language, content labels and branded content.
//
// `saved` is what Twitch has, `draft` is what's on screen. Each row's Change button is
// enabled while the two differ, and sends only that row.
import { api, log } from "../api.js";
import { icons } from "../icons.js";
import { navigate } from "../router.js";
import { showToast } from "../toast.js";
import { showErrorToast } from "../errors.js";
import { openWizard } from "../setup/wizard.js";
import { LABELS, LANGUAGES, LINKS, TAGS_MAX, TAG_LENGTH, TITLE_MAX } from "./stream-options.js";

const FIELDS = {
  title: "Title",
  tags: "Tags",
  language: "Stream language",
  labels: "Content classification",
  branded_content: "Branded content",
};

const state = { channel: null, category: null, matureGame: false, saved: null, draft: null, saving: null, loadId: 0 };
let root = null;
const $ = (sel) => root.querySelector(sel);
const length = (s) => [...s].length;

export const streamInfoTab = { id: "stream-info", title: "Stream Info", render, onShow: load };

const changeButton = (field) => `<button class="btn primary si-change" data-change="${field}">Change</button>`;
const link = (key, text) => `<span class="link" data-url="${LINKS[key]}">${text}</span>`;

function render(el) {
  root = el;
  root.innerHTML = `
    <div class="si">
      <h1>Stream Info</h1>
      <div class="si-status"></div>
      <div class="si-form" hidden>
        <div class="si-row">
          <label for="si-title">Title</label>
          <div>
            <div class="si-line"><input id="si-title" class="si-input" type="text" autocomplete="off" />${changeButton("title")}</div>
            <div class="si-under"><span class="si-error" id="si-title-error"></span><span class="si-count" id="si-title-count"></span></div>
          </div>
        </div>
        <div class="si-row">
          <span class="si-label">Category</span>
          <div><button class="si-category" title="Choose another category"><span class="si-art"><img alt="" hidden /></span><span class="si-cat-name"></span></button></div>
        </div>
        <div class="si-row">
          <label for="si-tag">Tags</label>
          <div>
            <div class="si-line">
              <div class="si-tag-box">${icons.search}<input id="si-tag" type="text" placeholder="Use Enter after each tag" autocomplete="off" spellcheck="false" /><button id="si-tag-add">Add Tag</button></div>
              ${changeButton("tags")}
            </div>
            <div class="si-tags-row"><div class="si-tags"></div><span class="si-count" id="si-tag-count"></span></div>
            <div class="si-error" id="si-tag-error" role="alert"></div>
            <p class="si-help">Add up to ${TAGS_MAX} tags. Each tag can be ${TAG_LENGTH} characters long with no spaces or special characters.</p>
          </div>
        </div>
        <div class="si-row">
          <label for="si-language">Stream Language</label>
          <div class="si-line"><select id="si-language" class="si-input"></select>${changeButton("language")}</div>
        </div>
        <div class="si-row">
          <span class="si-label" id="si-labels-name">Content Classification</span>
          <div>
            <div class="si-line">
              <div class="si-drop">
                <button class="si-input si-drop-btn" aria-expanded="false" aria-labelledby="si-labels-name"><span></span>${icons.chevron}</button>
                <div class="si-drop-list" hidden></div>
              </div>
              ${changeButton("labels")}
            </div>
            <p class="si-help">You are required to disclose if your content is not suitable for certain viewers. ${link("labels", "Learn more")}</p>
          </div>
        </div>
        <div class="si-row">
          <label for="si-branded">Branded Content</label>
          <div class="si-line">
            <input id="si-branded" type="checkbox" />
            <p class="si-help">Let viewers know if your stream features branded content. This includes paid product placement, endorsement, or other commercial relationships. To learn more, view our ${link("branded", "Help Center Article")} and our ${link("terms", "Terms of Service")}.</p>
            ${changeButton("branded_content")}
          </div>
        </div>
      </div>
    </div>`;

  root.querySelectorAll("[data-url]").forEach((a) => a.addEventListener("click", () => api.openUrl(a.dataset.url)));
  root.querySelectorAll("[data-change]").forEach((b) => b.addEventListener("click", () => save(b.dataset.change)));
  $(".si-category").addEventListener("click", () => navigate("browse"));
  $(".si-art img").addEventListener("load", (e) => { e.target.hidden = false; });

  $("#si-title").addEventListener("input", (e) => { state.draft.title = e.target.value; paint(); });
  $("#si-title").addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.isComposing) save("title"); });

  $("#si-tag").addEventListener("input", () => { $("#si-tag-error").textContent = ""; paint(); });
  $("#si-tag").addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.isComposing) addTag(); });
  $("#si-tag-add").addEventListener("click", () => { addTag(); $("#si-tag").focus(); });

  $("#si-language").addEventListener("change", (e) => { state.draft.language = e.target.value; paint(); });
  $("#si-branded").addEventListener("change", (e) => { state.draft.branded_content = e.target.checked; paint(); });

  buildLabelList();
}

// ---------- loading ----------
async function load() {
  if (state.saving) return;
  const id = ++state.loadId;
  if (!state.saved) $(".si-status").innerHTML = `<div class="si-loading"><span class="spinner big"></span>Getting your stream info…</div>`;
  try {
    const info = await api.streamInfo();
    if (id !== state.loadId) return; // something newer happened while this was loading
    apply(info);
    $(".si-status").innerHTML = "";
    $(".si-form").hidden = false;
    paint();
  } catch (err) {
    if (id !== state.loadId) return;
    log("error", "loading stream info failed", err);
    if (state.saved) showErrorToast(err, "Couldn't refresh your stream info");
    else showLoadError(err);
  }
}

function apply(info) {
  const next = {
    title: info.title,
    tags: info.tags,
    language: info.language,
    labels: info.labels.filter((l) => l !== "MatureGame"),
    branded_content: info.branded_content,
  };
  // Keep edits you haven't sent yet, unless this is a different channel.
  const keep = state.saved && state.channel === info.broadcaster_id;
  const draft = {};
  for (const f of Object.keys(FIELDS)) draft[f] = keep && isDirty(f) ? state.draft[f] : next[f];
  Object.assign(state, {
    channel: info.broadcaster_id, category: info.category, matureGame: info.labels.includes("MatureGame"), saved: next, draft,
  });
}

function showLoadError(err) {
  const setup = err && err.kind === "setup";
  $(".si-status").innerHTML = `
    <div class="empty">
      <h3>${setup ? "Missing Twitch-Cli or Incomplete Setup" : "Couldn't get your stream info"}</h3>
      <div class="detail"></div>
      <div>${setup ? `<button class="btn primary" data-act="wizard">Open Setup Wizard</button> ` : ""}<button class="btn" data-act="retry">Try again</button></div>
    </div>`;
  $(".si-status .detail").textContent = (err && err.message) || String(err);
  $('[data-act="retry"]').addEventListener("click", load);
  $('[data-act="wizard"]')?.addEventListener("click", () => openWizard());
}

// ---------- drawing ----------
const comparable = (v) => (Array.isArray(v) ? [...v].map((x) => x.toLowerCase()).sort().join("\n") : typeof v === "string" ? v.trim() : v);
const isDirty = (f) => comparable(state.saved[f]) !== comparable(state.draft[f]);

function canSave(f) {
  if (state.saving) return false;
  if (f === "title") return isDirty(f) && !titleProblem();
  if (f === "tags") return isDirty(f) || !!$("#si-tag").value.trim();
  return isDirty(f);
}

function titleProblem() {
  const t = state.draft.title.trim();
  if (!t) return "The title can't be empty.";
  if (length(t) > TITLE_MAX) return `The title can be ${TITLE_MAX} characters at most.`;
  return "";
}

function paint() {
  const d = state.draft;

  const title = $("#si-title");
  if (title.value !== d.title) title.value = d.title;
  $("#si-title-count").textContent = `${length(d.title.trim())}/${TITLE_MAX}`;
  $("#si-title-error").textContent = isDirty("title") ? titleProblem() : "";

  $(".si-cat-name").textContent = state.category ? state.category.name : "No category set";
  const img = $(".si-art img");
  const art = (state.category && state.category.box_art_url) || "";
  if (img.getAttribute("src") !== art) {
    img.hidden = true;
    img.setAttribute("src", art);
  }

  $("#si-tag-count").textContent = `${length($("#si-tag").value)}/${TAG_LENGTH}`;
  $(".si-tags").replaceChildren(...d.tags.map(tagChip));

  const select = $("#si-language");
  const known = LANGUAGES.some(([code]) => code === d.language);
  const options = known ? LANGUAGES : [[d.language, d.language || "Not set"], ...LANGUAGES];
  select.replaceChildren(...options.map(([code, name]) => new Option(name, code)));
  select.value = d.language;

  const on = LABELS.filter((l) => (l.auto ? state.matureGame : d.labels.includes(l.id)));
  $(".si-drop-btn span").textContent = on.length ? on.map((l) => l.name).join(", ") : "Select content labels";
  root.querySelectorAll(".si-drop-list input").forEach((box) => { box.checked = on.some((l) => l.id === box.value); });

  $("#si-branded").checked = d.branded_content;

  root.querySelectorAll("[data-change]").forEach((b) => {
    const busy = state.saving === b.dataset.change;
    b.disabled = !canSave(b.dataset.change);
    b.classList.toggle("busy", busy);
    b.innerHTML = busy ? `<span class="spinner"></span>Changing…` : "Change";
  });
}

function tagChip(tag) {
  const chip = document.createElement("span");
  chip.className = "si-chip";
  const x = document.createElement("button");
  x.innerHTML = icons.close;
  x.setAttribute("aria-label", `Remove ${tag}`);
  x.addEventListener("click", () => {
    state.draft.tags = state.draft.tags.filter((t) => t !== tag);
    $("#si-tag-error").textContent = "";
    paint();
  });
  chip.append(tag, x);
  return chip;
}

/** Moves the typed tag into the list. Returns false if it isn't allowed. */
function addTag() {
  const input = $("#si-tag");
  const tag = input.value.trim();
  if (!tag) return true;
  let problem = "";
  if (!/^[\p{L}\p{M}\p{N}]+$/u.test(tag)) problem = "Tags can't have spaces or special characters.";
  else if (length(tag) > TAG_LENGTH) problem = `Tags can be ${TAG_LENGTH} characters at most.`;
  else if (state.draft.tags.some((t) => t.toLowerCase() === tag.toLowerCase())) problem = "You already have that tag.";
  else if (state.draft.tags.length >= TAGS_MAX) problem = `You can have ${TAGS_MAX} tags at most. Remove one first.`;
  $("#si-tag-error").textContent = problem;
  if (problem) return false;
  state.draft.tags = [...state.draft.tags, tag];
  input.value = "";
  paint();
  return true;
}

function buildLabelList() {
  const list = $(".si-drop-list");
  const button = $(".si-drop-btn");
  list.innerHTML = LABELS.map((l) => `
    <label class="${l.auto ? "auto" : ""}"><input type="checkbox" value="${l.id}" ${l.auto ? "disabled" : ""} />
      <span>${l.name}${l.auto ? "<small>Twitch sets this from your category</small>" : ""}</span></label>`).join("");
  list.addEventListener("change", () => {
    state.draft.labels = [...list.querySelectorAll("input:checked:not(:disabled)")].map((i) => i.value);
    paint();
  });
  const open = (show) => {
    list.hidden = !show;
    button.setAttribute("aria-expanded", String(show));
  };
  button.addEventListener("click", () => open(list.hidden));
  document.addEventListener("pointerdown", (e) => { if (!e.target.closest(".si-drop")) open(false); });
  $(".si-drop").addEventListener("keydown", (e) => {
    if (e.key === "Escape") { open(false); button.focus(); }
  });
}

// ---------- saving ----------
async function save(field) {
  if (field === "tags" && !state.saving && !addTag()) return;
  if (!canSave(field)) return;
  const value = field === "title" ? state.draft.title.trim() : state.draft[field];
  state.saving = field;
  state.loadId++; // ignore a refresh that started before this change
  paint();
  try {
    await api.updateStreamInfo({ [field]: value });
    // Tidy the box to what was sent, unless it was edited again meanwhile.
    if (comparable(state.draft[field]) === comparable(value)) state.draft[field] = value;
    state.saved[field] = value;
    showToast({ type: "success", text: `${FIELDS[field]} Change Successful` });
  } catch (err) {
    log("error", `changing ${field} failed`, err);
    showErrorToast(err, `${FIELDS[field]} change failed`);
  } finally {
    state.saving = null;
    paint();
  }
}
