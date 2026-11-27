<div align="center">

# PC Wellbeing

**A calm, local-first digital wellbeing app for laptops.**
See where your screen time goes, apart from what runs in the background.

![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-2024-000000?logo=rust&logoColor=white)
![React](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black)
![Platforms](https://img.shields.io/badge/platform-Linux%20%28GNOME%29%20%7C%20Windows%20%7C%20macOS-4c8eda)
![Version](https://img.shields.io/badge/version-0.1.0-3fb950)

</div>

---

## Features

- **Screen time.**
  A daily ring and a ranked list of the apps you actually used, compared with the day before.
- **Background activity.**
  Apps that kept working while you weren't looking at them, such as music or a long compile, each counted on its own.
- **App details.**
  Each app's day by the hour, its sessions and longest session, its last 7 days, and a switch to stop tracking it.
- **Week report.**
  The weekly total and daily average, a bar for each day by category, your top apps, and your most active day and hour.
- **Categories.**
  Apps are sorted into Productive, Communication, Social, Entertainment, Browsing, Utilities, and Other automatically, and your own choice always wins.
- **Break reminders.**
  A gentle notification after an hour of continuous use, with Snooze and Skip; five minutes away counts as a break.
- **Tray quick view.**
  Today's total, the current app, the next break, and a one-click pause, without opening the window.
- **Private by design.**
  Everything stays on your computer, with no account, no telemetry, and no network access.
  Export everything as CSV or JSON, or delete it all, from Settings.

Later releases plan per-app data usage, app timers, and focus and bedtime modes.

---

## Download and install

> PC Wellbeing is in early development.
> Unsigned test builds appear on the [Releases](https://github.com/Soumadip-Mishra/PC-Wellbeing/releases) page as pre-releases, or build it yourself with the steps in [Build from source](#build-from-source).

| System | Status |
|---|---|
| Linux (GNOME 46 to 50 on Wayland) | Builds and tracks from source; test builds as `.deb` and `.AppImage` |
| Windows 10+ | Unsigned test builds as `-setup.exe`, being tested ([checklist](docs/testing-windows.md)) |
| macOS 13+ | Unsigned test builds as `.dmg` for Apple silicon and Intel, being tested ([checklist](docs/testing-macos.md)) |

Windows warns before running an unsigned installer: click **More info**, then **Run anyway**.
macOS blocks the first launch of an unsigned app: on macOS 15 or later click **Open Anyway** in System Settings > Privacy & Security; on macOS 13 or 14 right-click the app and choose **Open**.

---

## Where your data lives

| System | File |
|---|---|
| Linux | `~/.local/share/pc-wellbeing/pcw.db` (or `$XDG_DATA_HOME/pc-wellbeing/pcw.db`) |
| Windows | `%LOCALAPPDATA%\pc-wellbeing\pcw.db` |
| macOS | `~/Library/Application Support/pc-wellbeing/pcw.db` |

The database is readable only by you.
History older than 90 days is deleted automatically; change this in Settings > Your data.
Closing the window keeps tracking in the background; quit from the tray icon's menu (the menu bar icon on macOS), or from the menu at the top right of the window.

---

## Build from source

You need Rust, Node.js, and the system libraries Tauri uses.

1. Install Rust with [rustup](https://rustup.rs/):
   ```sh
   curl --proto '=https' --tlsv1.2 https://sh.rustup.rs -sSf | sh
   ```
2. Install [Node.js](https://nodejs.org/) LTS, which includes npm.
3. Install Tauri's system libraries.
   On Debian and Ubuntu:
   ```sh
   sudo apt update
   sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
   ```
   For Fedora, Arch, and other distributions, see [Tauri's prerequisites](https://v2.tauri.app/start/prerequisites/#linux).
   On macOS, install the Xcode Command Line Tools with `xcode-select --install` instead; the GNOME extension step below does not apply.

Then clone the repository, install the GNOME Shell extension, and start the app:

```sh
git clone https://github.com/Soumadip-Mishra/PC-Wellbeing.git
cd PC-Wellbeing
./scripts/install-gnome-extension.sh
cd app
npm install
npm run tauri dev
```

The extension tells the app which window has focus, since GNOME on Wayland gives apps no other way to see it.
If the script says enabling it failed, log out and back in, then run `gnome-extensions enable pc-wellbeing@local`.
Without it, total screen time still records but every app shows as "Unknown app".

The app opens its window and adds a tray icon to the top bar.
Ubuntu shows tray icons out of the box; stock GNOME needs an AppIndicator extension for them.

| Command | What it does |
|---|---|
| `npm run tauri dev` | Build and run the app, reloading on changes (from `app/`) |
| `npm test` | Run the Vitest test suite (from `app/`) |
| `npm run typecheck` | Run the TypeScript compiler without emitting files (from `app/`) |
| `cargo test --workspace` | Run the Rust tests |
| `cargo clippy --workspace --all-targets -- -D warnings` | Run the Rust linter |

---

## Command-line tracker

`pcw-cli` records and prints the same data without the app, which helps when debugging tracking.
Run it from the repository root with `cargo run -p pcw-cli -- <command>`.

| Command | What it does |
|---|---|
| `track` | Record foreground and background time until you type `q` |
| `today` | Show foreground and background time per app for a day |
| `spans` | Show the stored spans for a day |
| `exclude <app-id>` | Stop tracking an app |
| `include <app-id>` | Track an excluded app again |

Only one tracker records at a time.
The app waits while `pcw-cli track` is running and takes over when it stops.

---

## Credits

Built with [Tauri](https://v2.tauri.app/), [React](https://react.dev/), [Recharts](https://recharts.org/), and [SQLite](https://sqlite.org/).

---

## License

GPL-3.0-or-later.
See [LICENSE](LICENSE).
