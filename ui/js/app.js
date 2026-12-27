// App entry point: registers pages and FAQ sections, then opens Browse.
import { log, api } from "./api.js";
import { registerPage, navigate, setPageEnabled } from "./router.js";
import { browsePage } from "./pages/browse.js";
import { homePage, registerHomeTab } from "./pages/home.js";
import { streamInfoTab } from "./home/stream-info.js";
import { faqPage, registerFaqSection } from "./pages/faq.js";
import { settingsPage } from "./pages/settings.js";
import { openWizard, onWizardClosed } from "./setup/wizard.js";
import { twitchCliSection } from "./faq/twitch-cli.js";
import { showToast } from "./toast.js";

// Sidebar order: top group first, FAQ pinned to the bottom.
registerPage(browsePage);
registerPage(homePage);
registerPage(settingsPage);
registerPage(faqPage);

// Home sub-tabs (add more here).
registerHomeTab(streamInfoTab);

// FAQ sections (add more here).
registerFaqSection(twitchCliSection);

// Handy for future features and for poking around in debug mode.
window.TCP = { navigate, registerPage, registerHomeTab, registerFaqSection, setPageEnabled, showToast, api, openWizard };

api.appInfo().then((i) => log("info", `UI ready (v${i.version}, debug=${i.debug}, simulate_setup=${i.simulate_setup})`)).catch(() => {});
navigate("browse");

// Open the setup wizard whenever the Twitch CLI is missing or not set up (every start,
// not just the first), or always when simulate_setup=true.
api.setupStatus()
  .then((s) => { if (s.needs_setup) openWizard(); })
  .catch((e) => log("error", "setup check failed", e));

// After the wizard, reload the categories with the new setup.
onWizardClosed(() => navigate("browse", { reload: true }));

// Disable the browser right-click menu and reload keys so it feels like an app.
document.addEventListener("contextmenu", (e) => {
  if (!e.target.closest("input, .doc")) e.preventDefault();
});
document.addEventListener("keydown", (e) => {
  if (e.key === "F5" || (e.ctrlKey && e.key.toLowerCase() === "r")) e.preventDefault();
  if (e.ctrlKey && e.key.toLowerCase() === "f") {
    e.preventDefault();
    navigate("browse");
    document.querySelector("#browse-search")?.focus();
  }
});
