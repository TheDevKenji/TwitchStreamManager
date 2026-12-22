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

The app uses the Twitch CLI and your own login. If the CLI can't be found or isn't set up, the **setup wizard** opens by itself on every start. It installs Scoop and the Twitch CLI in the background (no terminal), helps you register your Twitch app, and logs you in with one click on **Authorize**. You can run it again any time from **Settings (gear icon) > Redo Setup Wizard**, or point it at an existing `twitch.exe` with **Specify Path**.

The only part done in a browser is registering the Twitch app (dev.twitch.tv, once) and clicking Authorize. Twitch has no way to do those without a browser.

### Testing the wizard without a VM

Set `simulate_setup=true` in config.ini and restart. The wizard opens on every start and every step runs its real checks (PowerShell version, admin rights, execution policy, network, Git, your Client ID/Secret checked with Twitch, a real browser login), but nothing on the PC changes: installs are skipped, config.ini isn't written, and the Twitch CLI is pointed at a throwaway config in `%LOCALAPPDATA%\TwitchCategoryPicker\setup-simulation` that is deleted when the wizard closes. The Details panel and the log show `[Simulation] Would run: ...` for every skipped command.

## config.ini (created next to the exe on first launch)

| Key | Default | What it does |
|---|---|---|
| `debug` | `false` | `true` opens a console window with live logs |
| `simulate_setup` | `false` | `true` always opens the setup wizard and simulates it (real checks, no changes) |
| `broadcaster_id` | blank | Your channel ID. Blank = looked up from your CLI login |
| `twitch_cli_path` | `twitch` | Command or full path for the Twitch CLI |

Logs: `logs\app.log` next to the exe (falls back to `%LOCALAPPDATA%\TwitchCategoryPicker\logs`).

## Project layout

```
build.bat                 one-click release build
src-tauri/src/main.rs     app start, config, commands the UI calls
src-tauri/src/twitch.rs   runs the Twitch CLI (hidden) and reads its JSON
src-tauri/src/setup.rs    setup wizard backend: Scoop / Twitch CLI install, configure, login (all hidden)
src-tauri/src/config.rs   config.ini
src-tauri/src/logger.rs   log file
ui/index.html, styles.css
ui/js/router.js           sidebar pages: registerPage(), navigate(), setPageEnabled()
ui/js/pages/browse.js     category grid, search, Set Category
ui/js/pages/home.js       Home placeholder (disabled for now)
ui/js/pages/faq.js        FAQ page: registerFaqSection()
ui/js/pages/settings.js   Settings page (Redo Setup Wizard)
ui/js/setup/wizard.js     setup wizard UI
ui/js/faq/twitch-cli.js   "Twitch-Cli Setup & Details" content
ui/js/toast.js            slide-up success / error popups
```

### Adding things later

- **Enable Home:** set `disabled: false` in `ui/js/pages/home.js` and put content in `render()`.
- **New FAQ tab:** make a file like `ui/js/faq/twitch-cli.js` exporting `{ id, title, render(el) }`, then add `registerFaqSection(yourSection)` in `ui/js/app.js`.
- **New sidebar page:** `registerPage({ id, label, icon, position: "top" | "bottom", render(el) })` in `ui/js/app.js`.

### Previewing the UI without building

Open a terminal in `ui` and run `python -m http.server 8765`, then visit http://localhost:8765. It uses fake categories so you can tweak the look quickly.
