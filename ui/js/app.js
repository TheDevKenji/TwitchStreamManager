// App entry point: registers pages and FAQ sections, then opens Browse.
import { log, api } from "./api.js";
import { registerPage, navigate, setPageEnabled } from "./router.js";
import { browsePage } from "./pages/browse.js";
import { homePage } from "./pages/home.js";
import { faqPage, registerFaqSection } from "./pages/faq.js";
import { twitchCliSection } from "./faq/twitch-cli.js";
import { showToast } from "./toast.js";

// Sidebar order: top group first, FAQ pinned to the bottom.
registerPage(browsePage);
registerPage(homePage);
registerPage(faqPage);

// FAQ sections (add more here).
registerFaqSection(twitchCliSection);

// Handy for future features and for poking around in debug mode.
window.TCP = { navigate, registerPage, registerFaqSection, setPageEnabled, showToast, api };

api.appInfo().then((i) => log("info", `UI ready (v${i.version}, debug=${i.debug})`)).catch(() => {});
navigate("browse");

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
