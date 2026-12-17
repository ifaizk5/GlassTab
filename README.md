<p align="center"><img src="brand/png/banner-readme-1600x400.png" alt="GlassTab: never leave your game." width="800"></p>

# GlassTab

[![CI](https://github.com/ifaizk5/GlassTab/actions/workflows/ci.yml/badge.svg)](https://github.com/ifaizk5/GlassTab/actions/workflows/ci.yml)

**Stop alt-tabbing.** GlassTab floats YouTube Shorts, TikTok, Reels, YouTube, Twitch, Kick or any website over your game, and you control it with hotkeys without ever leaving the game.

- **Click-through by default:** your clicks go to the game, not the video.
- **Hotkeys for everything:** next, pause, seek, volume and opacity.
- **One key to vanish:** `Alt+X` hides it, pauses the video and suspends the page.
- **Never touches the game:** no injection, no hooks, no memory reads; just a normal top-most window.
- **Small:** about a 2 MB app, written in Rust on Microsoft Edge WebView2.

Windows 10 (1809+) and 11, 64-bit. Early preview: expect rough edges.

## Download

Get the latest version from [Releases](https://github.com/ifaizk5/GlassTab/releases):

- **`GlassTab-Setup-<version>.exe`** (recommended): installs for your user, no admin rights, and installs WebView2 if needed.
- **`GlassTab-<version>-x64.exe`**: the app on its own; run it from anywhere. It needs the WebView2 runtime (built into Windows 11).

The downloads are not code-signed yet, so Windows SmartScreen may show "Windows protected your PC". Choose **More info → Run anyway**. See the [code signing policy](#code-signing-policy).

To remove GlassTab, uninstall it from Windows **Settings → Apps**. If you use the app on its own, quit it and delete the file.

After it starts, the overlay appears at the right edge of the screen and a blue dot appears in the system tray. Left-click the dot to show or hide the overlay; right-click it for presets, settings and Quit.

## Build from source

Requires Rust with the MSVC toolchain and the WebView2 runtime.

Double-click `run.bat`: it builds the app (the first time takes a few minutes), starts it and closes. Or run `cargo build --release` and start `target\release\glasstab.exe`.

## Installer

`installer\build-installer.bat` builds the app and writes `dist\GlassTab-Setup-<version>.exe` (needs Inno Setup 6: `winget install --id JRSoftware.InnoSetup --scope user`). The setup:

- installs for the current user only, no admin rights, to `%LOCALAPPDATA%\Programs\GlassTab`;
- adds a Start menu shortcut (desktop shortcut optional) and an Apps & features entry;
- downloads and installs Microsoft Edge WebView2 if the PC lacks it;
- asks you to quit a running GlassTab before installing or uninstalling;
- on uninstall removes the "Start with Windows" entry and offers to delete settings and site sign-ins (default: keep).

## Releasing

1. Set the new version in both `Cargo.toml` and `installer\glasstab.iss` and commit.
2. Push a matching tag, e.g. `git tag v0.2.1` then `git push origin v0.2.1`.

The [Release workflow](.github/workflows/release.yml) checks the versions match, runs the tests, builds the exe and installer, and publishes the GitHub release with SHA-256 checksums in the notes (the in-app updater requires them). To write the notes yourself, create a draft release for the tag first; the workflow adds the files and checksums to it. Running the workflow by hand from the Actions tab is a dry run: it builds everything and attaches the files to the run without publishing.

Once SignPath is set up (repository variable `SIGNPATH_ORGANIZATION_ID` and secret `SIGNPATH_API_TOKEN`), the workflow also signs the app and the setup, and waits up to two hours for each signing request to be approved in SignPath. The SignPath project uses the slug `GlassTab`, the policies `test-signing` (dry runs) and `release-signing` (tags), and [this artifact configuration](installer/signpath/artifact-configuration.xml).

## Hotkeys

| Action | Default |
| --- | --- |
| Show / hide | `Alt+X` (press twice quickly to hide and mute) |
| Interact mode (click, type, sign in) | `Alt+Z`; leave with `Alt+Z`, `Esc`, or 10 s idle |
| Play / pause | `Alt+Space` |
| Next / previous | `Alt+Down` / `Alt+Up` |
| Seek ±10 s | `Alt+Right` / `Alt+Left` |
| Volume up / down | `Alt+=` / `Alt+-` |
| Mute | `Alt+M` |
| Opacity up / down | `Alt+]` / `Alt+[` |
| Next preset | `Alt+Q` |

In Interact mode, Alt+drag moves the overlay and Alt+Shift+drag resizes it.

## Modes

- **Passive:** visible, click-through, never focused. The game keeps all input.
- **Interact:** the overlay takes focus. Focus goes back to the game when you leave this mode.
- **Hidden:** media is paused and the web view is suspended, so it uses almost no CPU.

## Settings

Choose **Settings…** in the tray menu. Changes apply as soon as you save, hotkeys included: click a shortcut and press the new keys. You can add your own sites there, with portrait sizing, a phone layout (the site's mobile version) and how next/previous works. The first time GlassTab starts, the settings window opens with a short welcome.

Settings are stored in `%APPDATA%\GlassTab\settings.json` (with `settings.bak.json` as a backup). Site sign-ins live in `%LOCALAPPDATA%\GlassTab\WebView2`, and errors are logged to `%LOCALAPPDATA%\GlassTab\glasstab.log`.

## Updates and crash reports

- **Updates:** GlassTab checks GitHub Releases at start-up and once a day. You can turn this off in Settings. When a newer version exists, the tray menu shows **Install update**; choosing it downloads the setup, checks it against the SHA-256 published in the release notes, installs it silently and restarts GlassTab. Releases must list `<sha256>  GlassTab-Setup-<version>.exe` in their notes.
- **Crash reports:** a crash writes a report to `%LOCALAPPDATA%\GlassTab\crash-report.txt`. On the next start GlassTab offers to open a pre-filled GitHub issue; nothing is sent unless you submit it.

## Code map

| File | Purpose |
| --- | --- |
| `src/main.rs` | Event loop, modes, actions |
| `src/win32.rs` | Window styles, focus, opacity, WebView2 suspend/mute, autostart |
| `src/inject.js` | In-page media controls and Interact-mode gestures |
| `src/settings.rs` | Settings with atomic save, backup and recovery (unit tested) |
| `src/pages.rs` | Local loading and error pages (never a blank overlay) |
| `src/settings_window.rs`, `src/settings.html` | Settings window and first-run welcome |
| `src/updater.rs` | Update check, download and checksum verification |
| `src/crash.rs` | Local crash reports and the GitHub issue link |
| `src/presets.rs`, `src/actions.rs`, `src/tray.rs` | Presets, hotkey actions, tray menu |
| `installer/` | Inno Setup script, icon and build script |
| `brand/` | Logo kit: every variation generated from one geometry ([guide](brand/README.md)) |
| `assets/`, `glasstab.rc`, `build.rs` | App icon embedded in the exe (also used by the tray) |

## Not in this version yet

Controller support, exclusive-fullscreen detection, hiding from screen capture and per-game layouts.

## Code signing policy

GlassTab is applying for free code signing; releases so far are **not signed**. Once it is accepted, this applies to every signed release:

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)

- **Committers and reviewers:** [ifaizk5](https://github.com/ifaizk5)
- **Approvers:** [ifaizk5](https://github.com/ifaizk5)
- **Privacy policy:** [PRIVACY.md](PRIVACY.md)

Only files built from this repository by its [Release workflow](.github/workflows/release.yml) are signed, changes from other contributors are reviewed first, and every signing request is approved by hand.

## License

[MIT](LICENSE)
