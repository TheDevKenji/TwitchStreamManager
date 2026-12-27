// Setup wizard: Scoop -> Twitch CLI -> Twitch app -> Log in -> Test.
// Every command runs hidden on the Rust side (see src-tauri/src/setup.rs); this file is only the UI.
//
//   openWizard()                 checks the PC and opens the wizard
//   openWizard({ redo: true })   from Settings > Redo Setup Wizard
//   onWizardClosed(cb)           cb(finished: boolean) after it closes

import { api, log, onSetupLog } from "../api.js";
import { icons } from "../icons.js";

const DEV_CONSOLE_CREATE = "https://dev.twitch.tv/console/apps/create";
const DEV_CONSOLE_APPS = "https://dev.twitch.tv/console/apps";
const TWOFA_HELP = "https://www.twitch.tv/settings/security";
const MISSING_TEXT =
  "Twitch-Cli doesn't seem to exist on this computer. Follow the setup wizard steps OR specify the path manually if you are sure twitch-cli does exist on this computer";

const STEPS = [
  { id: "scoop", label: "Scoop" },
  { id: "cli", label: "Twitch CLI" },
  { id: "app", label: "Twitch app" },
  { id: "login", label: "Log in" },
  { id: "test", label: "Test" },
];

const closedListeners = new Set();
export const onWizardClosed = (cb) => closedListeners.add(cb);

let w = null; // the open wizard

const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

export async function openWizard({ redo = false } = {}) {
  if (w) return;
  w = { redo, step: -1, done: {}, busy: false, status: null, appName: `Stream Manager ${1000 + Math.floor(Math.random() * 9000)}` };
  buildShell();
  setBody(`<div class="wz-loading"><span class="spinner big"></span>Checking this PC…</div>`);
  try {
    const s = await api.setupStatus(true);
    if (!w) return;
    w.status = s;
    w.sim = s.simulate;
    w.root.querySelector(".wz-badge").hidden = !s.simulate;
    // In a simulation nothing counts as done, so every step is walked through.
    w.done = s.simulate
      ? {}
      : {
          scoop: !!(s.scoop_path || s.cli_path),
          cli: !!s.cli_path,
          app: s.configured,
          login: s.logged_in && s.has_scope,
        };
    log("info", `wizard opened (redo=${redo}, reason=${s.reason}, simulate=${s.simulate})`);
    showStep(-1);
  } catch (e) {
    log("error", "setup status failed", e);
    setBody(errorBox(e));
  }
}

function buildShell() {
  const root = document.createElement("div");
  root.className = "wz-backdrop";
  root.innerHTML = `
    <div class="wizard" role="dialog" aria-modal="true" aria-label="Setup wizard">
      <header class="wz-head">
        <div class="wz-title">
          <h1>Twitch CLI Setup</h1>
          <span class="wz-badge" hidden title="simulate_setup=true in config.ini. Real checks run, but nothing on this PC is changed.">Simulation</span>
        </div>
        <button class="wz-x" aria-label="Close">${icons.close}</button>
      </header>
      <ol class="wz-steps">${STEPS.map((s, i) => `<li data-i="${i}"><span class="dot">${i + 1}</span><span class="lbl">${s.label}</span></li>`).join("")}</ol>
      <div class="wz-body"></div>
      <div class="wz-details">
        <button class="wz-details-toggle" type="button"><span class="chev">▸</span> Details</button>
        <pre class="wz-log" hidden></pre>
      </div>
      <footer class="wz-foot">
        <button class="btn" data-nav="back">Back</button>
        <span class="wz-foot-note"></span>
        <button class="btn primary" data-nav="next">Next</button>
      </footer>
    </div>`;
  document.body.append(root);
  w.root = root;
  w.body = root.querySelector(".wz-body");
  w.log = root.querySelector(".wz-log");
  w.back = root.querySelector('[data-nav="back"]');
  w.next = root.querySelector('[data-nav="next"]');
  w.note = root.querySelector(".wz-foot-note");

  root.querySelector(".wz-x").addEventListener("click", () => close(false));
  root.querySelector(".wz-details-toggle").addEventListener("click", () => toggleDetails());
  w.back.addEventListener("click", () => !w.busy && showStep(w.step - 1));
  w.next.addEventListener("click", () => !w.busy && w.onNext && w.onNext());
  root.querySelectorAll(".wz-steps li").forEach((li) =>
    li.addEventListener("click", () => {
      const i = Number(li.dataset.i);
      // Jump to any step that's done, or the first one that isn't.
      if (!w.busy && (i <= firstTodo() || w.done[STEPS[i].id])) showStep(i);
    })
  );
  onSetupLog(({ step, line }) => appendLog(step, line)).then((un) => (w ? (w.unlisten = un) : un && un()));
  requestAnimationFrame(() => root.classList.add("show"));
}

async function close(finished) {
  if (!w) return;
  if (w.busy) api.setupCancel().catch(() => {});
  const cur = w;
  w = null;
  if (typeof cur.unlisten === "function") cur.unlisten();
  cur.root.classList.remove("show");
  setTimeout(() => cur.root.remove(), 200);
  await api.setupFinish().catch(() => {});
  log("info", `wizard closed (finished=${finished})`);
  closedListeners.forEach((cb) => cb(finished));
}

// ---------------------------------------------------------------- shared bits

function setBody(html) {
  w.body.innerHTML = html;
  w.body.scrollTop = 0;
}

function toggleDetails(force) {
  const pre = w.log;
  const open = force ?? pre.hidden;
  pre.hidden = !open;
  w.root.querySelector(".wz-details-toggle .chev").textContent = open ? "▾" : "▸";
  if (open) pre.scrollTop = pre.scrollHeight;
}

function appendLog(step, line) {
  if (!w) return;
  const atBottom = w.log.scrollTop + w.log.clientHeight >= w.log.scrollHeight - 4;
  w.log.append(`[${step}] ${line}\n`);
  if (atBottom) w.log.scrollTop = w.log.scrollHeight;
  if (w.liveLine) w.liveLine.textContent = line.replace(/^> /, "");
}

function errorBox(e) {
  return `<div class="wz-alert error">${icons.alert}<div>${esc((e && e.message) || String(e))}</div></div>`;
}

const allDone = () => ["scoop", "cli", "app", "login"].every((id) => w.done[id]);
const startLabel = () => (allDone() ? "Run Setup Again" : Object.values(w.done).some(Boolean) ? "Continue Setup" : "Start Setup");

function firstTodo() {
  const i = STEPS.findIndex((s) => !w.done[s.id]);
  return i === -1 ? STEPS.length - 1 : i;
}

function updateRail() {
  w.root.querySelectorAll(".wz-steps li").forEach((li) => {
    const i = Number(li.dataset.i);
    const id = STEPS[i].id;
    li.classList.toggle("active", i === w.step);
    li.classList.toggle("done", !!w.done[id]);
    li.classList.toggle("clickable", i <= firstTodo() || !!w.done[id]);
    li.querySelector(".dot").innerHTML = w.done[id] ? icons.check : String(i + 1);
  });
  w.root.querySelector(".wz-steps").classList.toggle("welcome", w.step < 0);
  // The welcome screen has its own buttons; no footer or Details there.
  w.root.querySelector(".wz-foot").hidden = w.step < 0;
  w.root.querySelector(".wz-details").hidden = w.step < 0;
}

function setFoot({ back = true, next = "Next", nextEnabled = true, note = "" } = {}) {
  w.back.style.visibility = back ? "visible" : "hidden";
  w.next.hidden = !next;
  w.next.textContent = next || "";
  w.next.disabled = !nextEnabled;
  w.note.textContent = note;
}

function setBusy(on) {
  w.busy = on;
  w.back.disabled = on; // closing still works while busy (it cancels the step)
}

/** Runs a step action with a spinner on its button and an error box on failure. */
async function runAction(btn, fn, { busyText = "Working…", resultEl } = {}) {
  if (w.busy) return;
  const label = btn.innerHTML;
  const area = resultEl || w.body.querySelector(".wz-result");
  setBusy(true);
  btn.disabled = true;
  btn.classList.add("busy");
  btn.innerHTML = `<span class="spinner"></span>${esc(busyText)}`;
  if (area) area.innerHTML = `<div class="wz-live"><span class="live-line">Starting…</span></div>`;
  w.liveLine = area && area.querySelector(".live-line");
  try {
    const r = await fn();
    return r;
  } catch (e) {
    log("error", "setup step failed", e);
    if (area) {
      area.innerHTML = e && e.kind === "cancelled" ? "" : errorBox(e);
      area.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
    if (e && e.kind !== "cancelled") toggleDetails(true);
    return undefined;
  } finally {
    w && (w.liveLine = null);
    if (w) setBusy(false);
    btn.disabled = false;
    btn.classList.remove("busy");
    btn.innerHTML = label;
  }
}

function okLine(text, extra = "") {
  return `<div class="wz-alert ok">${icons.check}<div>${esc(text)}${extra}</div></div>`;
}

function copyable(value) {
  return `<span class="wz-copy"><code>${esc(value)}</code><button class="icon-btn" data-copy="${esc(value)}" title="Copy">${icons.copy}</button></span>`;
}

function wireCommon() {
  w.body.querySelectorAll("[data-copy]").forEach((b) =>
    b.addEventListener("click", async () => {
      await copyText(b.dataset.copy);
      b.classList.add("copied");
      b.innerHTML = icons.check;
      setTimeout(() => { b.classList.remove("copied"); b.innerHTML = icons.copy; }, 1200);
    })
  );
  w.body.querySelectorAll("[data-url]").forEach((a) => a.addEventListener("click", () => api.openUrl(a.dataset.url)));
}

async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const t = document.createElement("textarea");
    t.value = text;
    document.body.append(t);
    t.select();
    document.execCommand("copy");
    t.remove();
  }
}

function markDone(id, value = true) {
  w.done[id] = value;
  updateRail();
}

// ---------------------------------------------------------------- steps

function showStep(i) {
  if (!w) return;
  w.step = Math.max(-1, Math.min(i, STEPS.length - 1));
  w.onNext = null;
  updateRail();
  const id = w.step < 0 ? "welcome" : STEPS[w.step].id;
  ({ welcome, scoop, cli, app, login, test })[id]();
  wireCommon();
}

const nextStep = () => showStep(w.step + 1);

function stepHead(title, text) {
  return `<h2>${title}</h2><p class="wz-lead">${text}</p>`;
}

function simNote(text) {
  return w.sim ? `<div class="wz-sim">${icons.alert}<div><b>Simulation.</b> ${text}</div></div>` : "";
}

function welcome() {
  const s = w.status;
  const missing = s.reason === "missing";
  let intro;
  if (missing || w.sim) {
    intro = `<div class="wz-alert warn">${icons.alert}<div>${esc(MISSING_TEXT)}</div></div>`;
  } else if (s.reason === "incomplete") {
    intro = `<div class="wz-alert warn">${icons.alert}<div>The Twitch CLI is installed, but it isn't fully set up yet. The wizard starts at the first step that's missing.</div></div>`;
  } else {
    intro = okLine("Everything is already set up. You can run any step again, for example to log in with another account.");
  }

  const rows = [
    ["scoop", "Install Scoop", "Small installer for developer tools", "1 min"],
    ["cli", "Install the Twitch CLI", "Official Twitch tool this app uses", "1 min"],
    ["app", "Register your Twitch app", "In your browser, once", "2 min"],
    ["login", "Log in with Twitch", "One click on Authorize", "30 sec"],
    ["test", "Test", "Checks everything works", ""],
  ];
  setBody(`
    ${stepHead("Let's get this app connected to Twitch", "Everything runs in the background. You never need a terminal, and only steps 3 and 4 open your browser.")}
    ${intro}
    <ul class="wz-overview">
      ${rows.map(([id, t, d, time], i) => `
        <li class="${w.done[id] ? "done" : ""}">
          <span class="dot">${w.done[id] ? icons.check : i + 1}</span>
          <div><b>${t}</b><span>${d}</span></div>
          <em>${w.done[id] ? "Done" : time}</em>
        </li>`).join("")}
    </ul>
    <div class="wz-actions"><button class="btn primary big" data-act="start">${startLabel()}</button></div>

    <div class="wz-path">
      <h3>Specify Path</h3>
      <p>Already have the Twitch CLI somewhere else? Choose the folder that has <code>twitch.exe</code> in it.</p>
      <div class="path-row">
        <input type="text" id="wz-path" placeholder="C:\\Users\\you\\scoop\\shims" spellcheck="false" autocomplete="off" value="${esc(s.cli_path ? s.cli_path.replace(/\\[^\\]+$/, "") : "")}" />
        <button class="icon-btn folder" data-act="browse" title="Choose folder" aria-label="Choose folder">${icons.folder}</button>
        <button class="btn" data-act="use-path">Use Path</button>
      </div>
      <div class="wz-result path-result"></div>
    </div>`);
  setFoot({ back: false, next: null });

  const input = w.body.querySelector("#wz-path");
  const useBtn = w.body.querySelector('[data-act="use-path"]');
  const result = w.body.querySelector(".path-result");
  // All done (e.g. Redo Setup Wizard): walk through from the start.
  w.body.querySelector('[data-act="start"]').addEventListener("click", () => showStep(allDone() ? 0 : firstTodo()));
  w.body.querySelector('[data-act="browse"]').addEventListener("click", async () => {
    const p = await api.pickFolder().catch((e) => log("error", "folder picker", e));
    if (p) { input.value = p; useBtn.click(); }
  });
  input.addEventListener("keydown", (e) => e.key === "Enter" && useBtn.click());
  useBtn.addEventListener("click", async () => {
    const r = await runAction(useBtn, () => api.setupUseCliPath(input.value), { busyText: "Checking…", resultEl: result });
    if (!r) return;
    w.done.scoop = true;
    w.done.cli = true;
    result.innerHTML = okLine(r.message, r.path ? `<br><code>${esc(r.path)}</code>` : "");
    updateRail();
    setTimeout(() => w && showStep(firstTodo()), 1100);
  });
}

function scoop() {
  const s = w.status;
  const realDone = !!(s.scoop_path || s.cli_path);
  let state = "";
  if (!w.sim && s.cli_path && !s.scoop_path) state = okLine("Not needed: the Twitch CLI is already installed.");
  else if (w.done.scoop) state = okLine("Scoop is installed.", s.scoop_path ? `<br><code>${esc(s.scoop_path)}</code>` : "");

  setBody(`
    ${stepHead("Install Scoop", "Scoop is a small, open-source installer for command line tools. The Twitch CLI is installed through it. It goes into your user folder and doesn't need administrator rights.")}
    ${simNote(`Real checks run (PowerShell, admin rights, execution policy, network), but Scoop isn't installed. ${realDone ? "Scoop is really " + (s.scoop_path ? "installed at <code>" + esc(s.scoop_path) + "</code>" : "not needed here, the CLI exists") + "." : "Scoop isn't on this PC."}`)}
    <div class="wz-result">${state}</div>
    <div class="wz-actions"><button class="btn primary big" data-act="run">${w.done.scoop ? "Check Again" : "Install Scoop"}</button></div>
    <p class="wz-small">Runs the official installer from <span class="link" data-url="https://scoop.sh/">scoop.sh</span> in the background. If PowerShell's script policy blocks it, the policy is set to <code>RemoteSigned</code> for your user only, as Scoop recommends.</p>`);
  setFoot({ next: "Next", nextEnabled: !!w.done.scoop });
  w.onNext = nextStep;
  const btn = w.body.querySelector('[data-act="run"]');
  btn.addEventListener("click", async () => {
    const r = await runAction(btn, () => api.setupInstallScoop(), { busyText: "Installing Scoop…" });
    if (!r) return;
    if (r.path) w.status.scoop_path = r.path;
    w.body.querySelector(".wz-result").innerHTML = okLine(r.message);
    markDone("scoop");
    setFoot({ next: "Next", nextEnabled: true });
    btn.textContent = "Check Again";
  });
}

function cli() {
  const s = w.status;
  const state = w.done.cli ? okLine(`Twitch CLI is installed${s.cli_version ? " (" + s.cli_version + ")" : ""}.`, s.cli_path ? `<br><code>${esc(s.cli_path)}</code>` : "") : "";
  setBody(`
    ${stepHead("Install the Twitch CLI", "The official Twitch command line tool. This app runs it in the background to read categories and change yours, using your own login.")}
    ${simNote(`Real checks run (Git, GitHub reachable, latest version), but nothing is installed. ${s.cli_path ? "Your real Twitch CLI is used for the next steps, with a separate test login so your real login isn't touched." : "There's no real Twitch CLI here, so the next steps are simulated too."}`)}
    <div class="wz-result">${state}</div>
    <div class="wz-actions"><button class="btn primary big" data-act="run">${w.done.cli ? "Check Again" : "Install Twitch CLI"}</button></div>
    <p class="wz-small">Runs <code>scoop bucket add twitch …</code> and <code>scoop install twitch-cli</code> from <span class="link" data-url="https://github.com/twitchdev/scoop-bucket">twitchdev/scoop-bucket</span>. Without Git it installs straight from the same manifest.</p>`);
  setFoot({ next: "Next", nextEnabled: !!w.done.cli });
  w.onNext = nextStep;
  const btn = w.body.querySelector('[data-act="run"]');
  btn.addEventListener("click", async () => {
    const r = await runAction(btn, () => api.setupInstallCli(), { busyText: "Installing Twitch CLI…" });
    if (!r) return;
    if (r.path) w.status.cli_path = r.path;
    w.body.querySelector(".wz-result").innerHTML = okLine(r.message, r.path ? `<br><code>${esc(r.path)}</code>` : "");
    markDone("cli");
    setFoot({ next: "Next", nextEnabled: true });
    btn.textContent = "Check Again";
  });
}

function app() {
  const s = w.status;
  const already = w.done.app;
  setBody(`
    ${stepHead("Register your Twitch app", "Twitch only lets you do this part on its website. It takes about two minutes and you only do it once.")}
    ${simNote("Your Client ID and Secret are really checked with Twitch, then saved to a throwaway sandbox instead of your Twitch CLI settings.")}
    ${already ? `<div class="wz-result">${okLine(`Already set${s.client_id_hint && !w.sim ? " (Client ID " + s.client_id_hint + ")" : ""}.`, ` <button class="linkish" data-act="change">Use a different app</button>`)}</div>` : ""}
    <div class="wz-form" ${already ? "hidden" : ""}>
      <div class="sub">
        <span class="sub-num">1</span>
        <div>
          <b>Open the Twitch developer console</b> and log in with your streaming account.
          <div class="wz-actions left"><button class="btn primary" data-url="${DEV_CONSOLE_CREATE}">${icons.external}Open Developer Console</button></div>
          <p class="wz-small">Twitch asks you to turn on <span class="link" data-url="${TWOFA_HELP}">two-factor authentication</span> first if it's off.</p>
        </div>
      </div>
      <div class="sub">
        <span class="sub-num">2</span>
        <div>
          <b>Fill in the form</b> with these values, then click <b>Create</b>.
          <table class="wz-table">
            <tr><td>Name</td><td>${copyable(w.appName)}<span class="wz-hint">Any unique name. It can't contain "Twitch".</span></td></tr>
            <tr><td>OAuth Redirect URLs</td><td>${copyable("http://localhost:" + s.login_port)}<span class="wz-hint">Paste it, then click Add. Must match exactly.</span></td></tr>
            <tr><td>Category</td><td><code>Application Integration</code></td></tr>
            <tr><td>Client Type</td><td><code>Confidential</code></td></tr>
          </table>
        </div>
      </div>
      <div class="sub">
        <span class="sub-num">3</span>
        <div>
          <b>Click Manage</b> on your new app and paste its details here. Click <b>New Secret</b> to see the secret.
          <label class="wz-field"><span>Client ID</span>
            <input type="text" id="wz-id" spellcheck="false" autocomplete="off" placeholder="30 letters and numbers" /></label>
          <label class="wz-field"><span>Client Secret</span>
            <span class="secret-wrap"><input type="password" id="wz-secret" spellcheck="false" autocomplete="off" placeholder="30 letters and numbers" />
            <button class="icon-btn" type="button" data-act="reveal" title="Show">${icons.eye}</button></span></label>
          <p class="wz-small">Keep the secret off stream. It's checked with Twitch and handed to the Twitch CLI. This app doesn't store it.</p>
          <div class="wz-actions left"><button class="btn primary" data-act="save">Verify &amp; Save</button></div>
          <div class="wz-result"></div>
        </div>
      </div>
    </div>`);
  setFoot({ next: "Next", nextEnabled: !!w.done.app });
  w.onNext = nextStep;

  const form = w.body.querySelector(".wz-form");
  const change = w.body.querySelector('[data-act="change"]');
  if (change) change.addEventListener("click", () => { form.hidden = false; change.closest(".wz-result").remove(); });
  const id = w.body.querySelector("#wz-id");
  const secret = w.body.querySelector("#wz-secret");
  const reveal = w.body.querySelector('[data-act="reveal"]');
  reveal.addEventListener("click", () => {
    const show = secret.type === "password";
    secret.type = show ? "text" : "password";
    reveal.innerHTML = show ? icons.eyeOff : icons.eye;
  });
  // Pasting often brings spaces or line breaks along.
  [id, secret].forEach((el) => el.addEventListener("input", () => { el.value = el.value.replace(/\s+/g, ""); }));
  const save = w.body.querySelector('[data-act="save"]');
  secret.addEventListener("keydown", (e) => e.key === "Enter" && save.click());
  save.addEventListener("click", async () => {
    const resultEl = form.querySelector(".wz-result");
    if (!id.value || !secret.value) {
      resultEl.innerHTML = errorBox({ message: "Paste both the Client ID and the Client Secret first." });
      return;
    }
    const r = await runAction(save, () => api.setupConfigure(id.value, secret.value), { busyText: "Checking with Twitch…", resultEl });
    if (!r) return;
    resultEl.innerHTML = okLine(r.message);
    secret.value = "";
    markDone("app");
    // Logging in again is needed with a new app.
    w.done.login = false;
    updateRail();
    setFoot({ next: "Next", nextEnabled: true });
    setTimeout(() => w && w.step === 2 && nextStep(), 900);
  });
}

function login() {
  const s = w.status;
  setBody(`
    ${stepHead("Log in with Twitch", "Your browser opens Twitch's Authorize page. Click <b>Authorize</b>, then come back here. The app picks up the login by itself, so there's nothing to copy or paste.")}
    ${simNote("This is a real login in your browser, but the token goes into the sandbox, so your real Twitch CLI login stays as it is.")}
    <div class="wz-result">${w.done.login ? okLine("Logged in with permission to change your stream info.") : ""}</div>
    <div class="wz-actions">
      <button class="btn primary big" data-act="login">${w.done.login ? "Log in Again" : "Log in with Twitch"}</button>
      <button class="btn" data-act="cancel" hidden>Cancel</button>
    </div>
    <div class="wz-tip" hidden>
      <b>Browser shows "redirect_mismatch"?</b> Your app's OAuth Redirect URL must be exactly ${copyable("http://localhost:" + s.login_port)}.
      <span class="link" data-url="${DEV_CONSOLE_APPS}">Open your apps</span>, fix it, save, then try again.
      <br><b>Browser didn't open?</b> Cancel and click Log in again.
    </div>
    <p class="wz-small">Permission asked for: <code>${esc(s.scope)}</code> (change your stream's category, title and other info). ${w.done.login ? `<button class="linkish" data-act="switch">Log in with a different account</button>` : ""}</p>`);
  setFoot({ next: "Next", nextEnabled: !!w.done.login });
  w.onNext = nextStep;

  const btn = w.body.querySelector('[data-act="login"]');
  const cancel = w.body.querySelector('[data-act="cancel"]');
  const tip = w.body.querySelector(".wz-tip");
  cancel.addEventListener("click", () => api.setupCancel());
  const go = async (switchAccount) => {
    cancel.hidden = false;
    const tipTimer = setTimeout(() => (tip.hidden = false), 25000);
    const r = await runAction(btn, () => api.setupLogin(switchAccount), { busyText: "Waiting for Authorize in your browser…" });
    clearTimeout(tipTimer);
    if (!w) return;
    cancel.hidden = true;
    if (!r) return;
    tip.hidden = true;
    w.body.querySelector(".wz-result").innerHTML = okLine(r.message);
    markDone("login");
    setFoot({ next: "Next", nextEnabled: true });
    setTimeout(() => w && w.step === 3 && nextStep(), 700);
  };
  btn.addEventListener("click", () => go(false));
  const sw = w.body.querySelector('[data-act="switch"]');
  if (sw) sw.addEventListener("click", () => go(true));
}

function test() {
  setBody(`
    ${stepHead("Test", "Asks Twitch who you're logged in as, using the same Twitch CLI this app uses.")}
    <div class="wz-result"></div>
    <div class="wz-actions"><button class="btn big" data-act="retry" hidden>Try Again</button></div>`);
  setFoot({ next: "Finish", nextEnabled: false });
  w.onNext = () => close(true);
  const btn = w.body.querySelector('[data-act="retry"]');
  const run = async () => {
    btn.hidden = false;
    const u = await runAction(btn, () => api.setupTest(), { busyText: "Checking…" });
    if (!w) return;
    if (!u) return;
    btn.hidden = true;
    const avatar = u.profile_image_url
      ? `<img src="${esc(u.profile_image_url)}" alt="" />`
      : `<span class="avatar-fallback">${icons.user}</span>`;
    w.body.querySelector(".wz-result").innerHTML = `
      <div class="wz-user">${avatar}
        <div><span class="muted">Logged in as</span><b>${esc(u.display_name || u.login)}</b><span class="muted">Channel ID ${esc(u.id)}</span></div>
      </div>
      ${okLine(w.sim ? "Simulation complete. Nothing on this PC was changed, and the sandbox login is deleted when you click Finish." : "All set! Click Finish and pick a category.")}`;
    markDone("test");
    setFoot({ next: "Finish", nextEnabled: true });
  };
  btn.addEventListener("click", run);
  run();
}
