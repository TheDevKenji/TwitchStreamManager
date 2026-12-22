// Settings page (gear icon, bottom of the sidebar, above FAQ).
import { api } from "../api.js";
import { icons } from "../icons.js";
import { openWizard } from "../setup/wizard.js";

export const settingsPage = {
  id: "settings",
  label: "Settings",
  icon: icons.settings,
  position: "bottom",
  render(root) {
    root.innerHTML = `
      <div class="scroll">
        <div class="settings">
          <h1>Settings</h1>
          <section class="set-card">
            <div class="set-row">
              <div>
                <h3>Setup Wizard</h3>
                <p>Runs the Scoop and Twitch CLI setup again. Use it to reinstall, switch to another Twitch app, or log in with a different account.</p>
              </div>
              <button class="btn primary" id="redo-setup">Redo Setup Wizard</button>
            </div>
          </section>
          <section class="set-card">
            <h3>About this install</h3>
            <table class="set-info">
              <tr><td>Twitch CLI</td><td><code id="set-cli">…</code></td></tr>
              <tr><td>Settings file</td><td><code id="set-cfg">…</code></td></tr>
              <tr><td>Log file</td><td><code id="set-log">…</code></td></tr>
              <tr><td>Simulate setup</td><td><span id="set-sim">…</span></td></tr>
            </table>
            <p class="muted small">Change <code>debug</code> or <code>simulate_setup</code> in the settings file, then restart the app.</p>
          </section>
        </div>
      </div>`;
    root.querySelector("#redo-setup").addEventListener("click", () => openWizard({ redo: true }));
  },
  onShow() {
    refresh();
  },
};

async function refresh() {
  try {
    const i = await api.appInfo();
    const set = (id, v) => (document.getElementById(id).textContent = v);
    set("set-cli", i.cli_path || "Not found");
    set("set-cfg", i.config_path);
    set("set-log", i.log_path || "(not writable)");
    set("set-sim", i.simulate_setup ? "On (the wizard only simulates, nothing is changed)" : "Off");
  } catch {}
}
