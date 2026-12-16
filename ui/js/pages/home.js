// Home page placeholder. It's registered but disabled (greyed out in the sidebar).
// To turn it on later: set `disabled: false` here, or call setPageEnabled("home", true).
import { icons } from "../icons.js";

export const homePage = {
  id: "home",
  label: "Home",
  icon: icons.home,
  position: "top",
  disabled: true,
  render(root) {
    root.innerHTML = `<div class="blank-page"></div>`;
  },
};
