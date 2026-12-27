// Red popup for a failed Twitch call. Offers the setup wizard when the CLI is the problem.
import { showToast } from "./toast.js";
import { openWizard } from "./setup/wizard.js";

export function showErrorToast(err, fallbackText) {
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
