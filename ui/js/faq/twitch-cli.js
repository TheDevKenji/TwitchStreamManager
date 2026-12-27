// FAQ section: "Twitch-Cli Setup & Details"
import { api } from "../api.js";
import { openWizard } from "../setup/wizard.js";

const LINKS = {
  scoop: "https://scoop.sh/",
  cliDocs: "https://dev.twitch.tv/docs/cli/",
  tokenDocs: "https://dev.twitch.tv/docs/cli/token-command/",
  console: "https://dev.twitch.tv/console/apps",
  scopes: "https://dev.twitch.tv/docs/authentication/scopes/",
};

const code = (cmd) =>
  `<div class="code"><button class="copy">Copy</button><span class="cmd"></span></div>`.replace(
    '<span class="cmd"></span>',
    `<span class="cmd">${escapeHtml(cmd)}</span>`
  );

function escapeHtml(s) {
  return s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
}

const step = (n, title, body) => `
  <div class="step"><div class="step-num">${n}</div>
    <div class="step-body"><h3>${title}</h3>${body}</div></div>`;

const link = (key, text) => `<span class="link" data-url="${LINKS[key]}">${text}</span>`;

export const twitchCliSection = {
  id: "twitch-cli",
  title: "Twitch-Cli Setup & Details",
  render(el) {
    el.innerHTML = `
    <div class="doc">
      <h1>Twitch-Cli Setup &amp; Details</h1>
      <p class="lead">This app changes your stream category through the official Twitch CLI, using your own login.
      It never sees your client secret or tokens. Set the CLI up once with the steps below and the app is ready.</p>

      <div class="note warn"><b>Streaming?</b> Keep your Client Secret and the output of <code>twitch token</code> off screen.
      Anyone who sees them can control your channel. If one leaks, open the Twitch developer console and click <b>New Secret</b>.</div>

      <div class="note"><b>Easiest way:</b> the setup wizard does all of this for you in the background, no terminal needed.
      <div style="margin-top:8px"><button class="btn primary" id="faq-wizard">Open Setup Wizard</button></div>
      The same wizard is under Settings (gear icon) &gt; Redo Setup Wizard.</div>

      <h2>Manual setup (about 10 minutes)</h2>

      ${step(1, "Install Scoop", `
        <p>Scoop is a small installer for command line tools. Open <b>PowerShell</b> (not as admin) and run these two lines, one at a time.
        Skip this step if <code>scoop --version</code> already works.</p>
        ${code("Set-ExecutionPolicy -ExecutionPolicy RemoteSigned -Scope CurrentUser")}
        ${code("Invoke-RestMethod -Uri https://get.scoop.sh | Invoke-Expression")}
        <p>More info: ${link("scoop", "scoop.sh")}</p>`)}

      ${step(2, "Install the Twitch CLI", `
        <p>In the same PowerShell window:</p>
        ${code("scoop bucket add twitch https://github.com/twitchdev/scoop-bucket.git")}
        ${code("scoop install twitch-cli")}
        <p>Check it worked (it prints a version number):</p>
        ${code("twitch version")}`)}

      ${step(3, "Register a Twitch application", `
        <ol>
          <li>Open the ${link("console", "Twitch developer console")} and log in with your streaming account.</li>
          <li>Click <b>Register Your Application</b>.</li>
          <li><b>Name:</b> anything unique, for example <code>YourName Stream Manager</code>.</li>
          <li><b>OAuth Redirect URLs:</b> exactly <code>http://localhost:3000</code></li>
          <li><b>Category:</b> Application Integration. <b>Client Type:</b> Confidential.</li>
          <li>Click <b>Create</b>, then <b>Manage</b>. Copy the <b>Client ID</b>, and click <b>New Secret</b> to get the <b>Client Secret</b>.</li>
        </ol>`)}

      ${step(4, "Give the CLI your app's ID and secret", `
        <p>Run this and paste the Client ID and Client Secret from step 3 when it asks:</p>
        ${code("twitch configure")}`)}

      ${step(5, "Log in with permission to change your stream info", `
        <p>This opens your browser. Click <b>Authorize</b>. The scope <code>channel:manage:broadcast</code> is what allows category, title and other stream info changes.</p>
        ${code('twitch token -u -s "channel:manage:broadcast"')}
        <p>Docs: ${link("tokenDocs", "token command")} · ${link("scopes", "all scopes")}</p>`)}

      ${step(6, "Test it", `
        <p>This should print your account details, including your <code>id</code> (your broadcaster ID):</p>
        ${code("twitch api get users")}
        <p>Now restart this app and click <b>Set Category</b> on any category.</p>`)}

      <h2>How this app uses the Twitch CLI</h2>
      <table>
        <tr><th>What</th><th>Command the app runs (hidden)</th></tr>
        <tr><td>Top categories list</td><td><code>twitch api get games/top -q first=100</code></td></tr>
        <tr><td>Search</td><td><code>twitch api get search/categories -q query=…</code></td></tr>
        <tr><td>Read your current category</td><td><code>twitch api get channels -q broadcaster_id=…</code></td></tr>
        <tr><td>Set the category</td><td><code>twitch api patch channels -q broadcaster_id=… -b {"game_id":"…"}</code></td></tr>
        <tr><td>Read your stream info (Home)</td><td><code>twitch api get channels -q broadcaster_id=…</code>, then <code>twitch api get games -q id=…</code> for the category picture</td></tr>
        <tr><td>Change title, tags, language, labels or branded content</td><td><code>twitch api patch channels -q broadcaster_id=… -b {"title":"…"}</code> (only the part you changed is sent)</td></tr>
        <tr><td>Find your channel ID</td><td><code>twitch api get users</code> (only if <code>broadcaster_id</code> is blank in config.ini)</td></tr>
      </table>

      <h2>Troubleshooting</h2>
      <h3>"twitch is not recognized" / Twitch CLI not found</h3>
      <p>Close and reopen PowerShell after installing, then try <code>twitch version</code>. If it still fails, redo step 2.
      If the CLI lives somewhere unusual, put its full path in <code>twitch_cli_path</code> in config.ini.</p>
      <h3>401 Unauthorized / Invalid OAuth token</h3>
      <p>Your login expired or was revoked. Run step 5 again.</p>
      <h3>Missing scope: channel:manage:broadcast</h3>
      <p>You logged in without the right permission. Run step 5 again, exactly as written.</p>
      <h3>Client ID or secret errors</h3>
      <p>Run step 4 again. If you made a new secret in the developer console, the old one stops working.</p>
      <h3>Browser says "redirect_mismatch"</h3>
      <p>The redirect URL in your Twitch app must be exactly <code>http://localhost:3000</code> (step 3).</p>

      <h2>Files</h2>
      <table>
        <tr><td>Settings</td><td><code id="cfg-path">config.ini next to the app</code></td></tr>
        <tr><td>Log file</td><td><code id="log-path">logs\\app.log next to the app</code></td></tr>
      </table>
      <p>Set <code>debug=true</code> in config.ini and restart to see a live console window with the same log lines.</p>
      <p>Keep the CLI current with <code>scoop update twitch-cli</code>. Full docs: ${link("cliDocs", "Twitch CLI documentation")}.</p>
    </div>`;

    el.querySelectorAll(".code .copy").forEach((btn) =>
      btn.addEventListener("click", async () => {
        const text = btn.parentElement.querySelector(".cmd").textContent;
        await copy(text);
        btn.textContent = "Copied";
        setTimeout(() => (btn.textContent = "Copy"), 1200);
      })
    );
    el.querySelectorAll("[data-url]").forEach((a) => a.addEventListener("click", () => api.openUrl(a.dataset.url)));
    el.querySelector("#faq-wizard").addEventListener("click", () => openWizard({ redo: true }));

    api.appInfo().then((info) => {
      if (info.config_path) el.querySelector("#cfg-path").textContent = info.config_path;
      if (info.log_path) el.querySelector("#log-path").textContent = info.log_path;
    }).catch(() => {});
  },
};

async function copy(text) {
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
