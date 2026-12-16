# Twitch Category Picker

A small Windows app to browse Twitch categories and set your stream category with one click.
Built with Rust + [Tauri 2](https://v2.tauri.app/) (the UI is HTML/CSS shown through Windows' built-in WebView2).

## Build the .exe

Needs: Rust (rustup, MSVC toolchain) and the Visual Studio C++ Build Tools, which you already have if `cargo build` works for other projects.

1. Double-click `build.bat`.
2. Wait for "Done!". The app is `dist\TwitchCategoryPicker.exe`.

Or by hand: `cd src-tauri` then `cargo build --release`. The exe lands in `src-tauri\target\release\`.

You can copy `TwitchCategoryPicker.exe` anywhere. The UI is built into it.

## Before first use

The app uses the Twitch CLI and your own login. If it isn't set up yet, open the app, click the **?** at the bottom of the sidebar and follow **Twitch-Cli Setup & Details**. The login needs the `channel:manage:broadcast` scope:

```
twitch token -u -s "channel:manage:broadcast"
```

## config.ini (created next to the exe on first launch)

| Key | Default | What it does |
|---|---|---|
| `debug` | `false` | `true` opens a console window with live logs |
| `broadcaster_id` | blank | Your channel ID. Blank = looked up from your CLI login |
| `twitch_cli_path` | `twitch` | Command or full path for the Twitch CLI |

Logs: `logs\app.log` next to the exe (falls back to `%LOCALAPPDATA%\TwitchCategoryPicker\logs`).

## Project layout

```
build.bat                 one-click release build
src-tauri/src/main.rs     app start, config, commands the UI calls
src-tauri/src/twitch.rs   runs the Twitch CLI (hidden) and reads its JSON
src-tauri/src/config.rs   config.ini
src-tauri/src/logger.rs   log file
ui/index.html, styles.css
ui/js/router.js           sidebar pages: registerPage(), navigate(), setPageEnabled()
ui/js/pages/browse.js     category grid, search, Set Category
ui/js/pages/home.js       Home placeholder (disabled for now)
ui/js/pages/faq.js        FAQ page: registerFaqSection()
ui/js/faq/twitch-cli.js   "Twitch-Cli Setup & Details" content
ui/js/toast.js            slide-up success / error popups
```

### Adding things later

- **Enable Home:** set `disabled: false` in `ui/js/pages/home.js` and put content in `render()`.
- **New FAQ tab:** make a file like `ui/js/faq/twitch-cli.js` exporting `{ id, title, render(el) }`, then add `registerFaqSection(yourSection)` in `ui/js/app.js`.
- **New sidebar page:** `registerPage({ id, label, icon, position: "top" | "bottom", render(el) })` in `ui/js/app.js`.

### Previewing the UI without building

Open a terminal in `ui` and run `python -m http.server 8765`, then visit http://localhost:8765. It uses fake categories so you can tweak the look quickly.
