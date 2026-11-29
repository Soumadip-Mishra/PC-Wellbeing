<div align="center">

<img src="app/src-tauri/icons/128x128@2x.png" alt="PC Wellbeing icon" width="112" />

# PC Wellbeing

**A calm, local-first digital wellbeing app for laptops.**
See where your screen time goes, apart from what runs in the background.

![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-2024-000000?logo=rust&logoColor=white)
![React](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black)
![Platforms](https://img.shields.io/badge/platform-Linux%20%28GNOME%20%7C%20KDE%29%20%7C%20Windows%20%7C%20macOS-4c8eda)
![Version](https://img.shields.io/badge/version-0.1.0-3fb950)
![License](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)

[Download](https://github.com/Soumadip-Mishra/PC-Wellbeing/releases) ·
[Installation guide](docs/install.md) ·
[Build from source](#-build-from-source) ·
[Report a problem](https://github.com/Soumadip-Mishra/PC-Wellbeing/issues)

</div>

---

## 📖 Contents

- [Features](#-features)
- [Supported systems](#-supported-systems)
- [Download and install](#-download-and-install)
- [How it works](#-how-it-works)
- [Privacy and your data](#-privacy-and-your-data)
- [Tech stack](#-tech-stack)
- [Project structure](#-project-structure)
- [Build from source](#-build-from-source)
- [Command-line tracker](#-command-line-tracker)
- [Roadmap](#-roadmap)
- [License](#-license)

---

## ✨ Features

- **⏱️ Screen time:** a daily ring and a ranked list of the apps you actually used, compared with the day before.
- **🎵 Background activity:** apps that kept working while you weren't looking at them, such as music or a long compile, each counted on its own.
- **🔎 App details:** each app's day by the hour, its sessions and longest session, its last 7 days, and a switch to stop tracking it.
- **📅 Week report:** the weekly total and daily average, a bar for each day by category, your top apps, and your most active day and hour.
- **🏷️ Categories:** apps are sorted into Productive, Communication, Social, Entertainment, Browsing, Utilities, and Other automatically, and your own choice always wins.
- **☕ Break reminders:** a gentle notification after an hour of continuous use, with Snooze and Skip; five minutes away counts as a break.
- **📌 Tray quick view:** today's total, the current app, the next break, and a one-click pause, without opening the window.
- **🌗 Light and dark themes:** follows your system, or pick one in Settings.
- **🔒 Private by design:** everything stays on your computer, with no account, no telemetry, and no network access.
- **📤 Export or delete:** export everything as CSV or JSON, or delete it all, from Settings.

---

## 💻 Supported systems

| System | Status | Download |
|---|---|---|
| 🐧 Linux, GNOME 46 to 50 or KDE Plasma 6, on Wayland | Tracks apps; test builds available, KDE being tested ([checklist](docs/testing-kde.md)) | `.deb`, `.AppImage` |
| 🪟 Windows 10 and 11 | Unsigned test builds, being tested ([checklist](docs/testing-windows.md)) | `-setup.exe` |
| 🍎 macOS 13 and later, Apple silicon and Intel | Unsigned test builds, being tested ([checklist](docs/testing-macos.md)) | `.dmg` |

The same Linux packages work on GNOME and KDE Plasma.
On other Linux desktops, the app opens but cannot see which app is in focus.

---

## 📥 Download and install

> PC Wellbeing is in early development.
> Unsigned test builds appear on the [Releases](https://github.com/Soumadip-Mishra/PC-Wellbeing/releases) page as pre-releases.

The [installation guide](docs/install.md) covers every system step by step, plus first-run permissions, updating, uninstalling, and troubleshooting.
In short:

- **🪟 Windows:** run the `-setup.exe`.
  SmartScreen warns because it is unsigned: click **More info**, then **Run anyway**.
  It installs for your user only, with no administrator password.
- **🍎 macOS:** open the `.dmg` for your Mac (`aarch64` for Apple silicon, `x64` for Intel) and drag the app to Applications.
  On the first launch, click **Open Anyway** in System Settings > Privacy & Security on macOS 15 or later, or right-click the app and choose **Open** on macOS 13 or 14.
- **🐧 Debian and Ubuntu:** `sudo apt install ./PC.Wellbeing_*_amd64.deb`
- **🐧 Other Linux:** `chmod +x PC.Wellbeing_*_amd64.AppImage`, then run it.
  It adds itself to the app grid on its first start.

On first run, a short setup asks for your calendar (time zone, day start, week start) and the permissions your system needs:

| System | Permissions |
|---|---|
| Linux (GNOME) | GNOME Shell extension (needs one log out and back in), Start at login |
| Linux (KDE Plasma) | KWin script (turns on right away), Start at login |
| Windows | Notifications, Start at login |
| macOS | Notifications, Start at login, and Accessibility only while window title recording is on |

---

## ⚙️ How it works

PC Wellbeing checks which app is in focus once a second and records it as a span of time.
Time stops counting after 5 minutes without keyboard or mouse input (you can change this), and while the screen is locked.
Every 5 seconds it also looks for apps working in the background: an app counts when it plays audio or uses more than 5% CPU while it is not the app in focus.

How each system reports focus, idle time, and background work:

| | Linux (GNOME on Wayland) | Linux (KDE Plasma 6) | Windows | macOS |
|---|---|---|---|---|
| **App in focus** | A small bundled GNOME Shell extension, over D-Bus | A small bundled KWin script, over D-Bus | Win32 | NSWorkspace |
| **Idle and lock** | Mutter's idle monitor and the GNOME screensaver | The Wayland idle-notify protocol and the freedesktop screensaver | Win32 | The window server's input counters and the login session |
| **Background CPU** | cgroups | cgroups | Process times | Process times |
| **Background audio** | PipeWire | PipeWire | WASAPI | Core Audio |
| **Start at login** | `~/.config/autostart` | `~/.config/autostart` | The per-user Run key | SMAppService |

Wayland gives apps no way to see the focused window, which is why Linux needs the Shell extension on GNOME and the KWin script on KDE Plasma.
Window titles are never recorded unless you turn on **Record window titles** in Settings.

---

## 🔐 Privacy and your data

- PC Wellbeing makes no network connections and has no account or telemetry.
- Everything is kept in one SQLite database that only your user can read:

  | System | File |
  |---|---|
  | Linux | `~/.local/share/pc-wellbeing/pcw.db` (or `$XDG_DATA_HOME/pc-wellbeing/pcw.db`) |
  | Windows | `%LOCALAPPDATA%\pc-wellbeing\pcw.db` |
  | macOS | `~/Library/Application Support/pc-wellbeing/pcw.db` |

- History older than 90 days is deleted automatically; change this in **Settings > Your data**.
- **Settings > Your data** also exports everything as CSV or JSON, exports logs for bug reports (logs never contain window titles), and deletes all data.
- Closing the window keeps tracking in the background.
  Quit from the tray icon's menu (the menu bar icon on macOS), or from the menu at the top right of the window.

---

## 🛠️ Tech stack

### 🖥️ Desktop app

- **🦀 Rust (2024 edition):** the tracker, storage, and every system integration.
- **🪶 Tauri v2:** the native window, tray icon, and installers for each system.
- **🔔 Tauri plugins:** notifications for break reminders, dialogs for export, and single-instance so a second launch shows the running app.

### 🎨 Interface

- **⚛️ React 19** with **TypeScript**: the dashboard, reports, and settings.
- **⚡ Vite:** dev server and production build.
- **🎨 Tailwind CSS v4:** styling and the light and dark themes.
- **📊 Recharts:** the hourly, daily, and weekly charts.
- **🗂️ Radix UI Tabs:** accessible tab switching.

### 🧠 Core (`pcw-core`)

- **🗄️ SQLite** through **rusqlite** (bundled): spans, categories, and settings, with migrations.
- **🕰️ jiff:** time zones and calendar grouping of days and weeks.
- **🐧 zbus:** D-Bus calls to GNOME Shell, Mutter, KWin, PowerDevil, and the screensaver on Linux.
- **🐧 wayland-client:** idle time from the compositor on KDE Plasma.
- **🪟 windows-rs:** Win32, WASAPI, and registry calls on Windows.
- **🍎 objc2:** AppKit, Core Audio, Accessibility, and SMAppService calls on macOS.

### 🧪 Quality

- **🧪 Vitest** for the interface and **cargo test** for the Rust code.
- **📏 Clippy** with warnings as errors, and TypeScript in strict mode.
- **🤖 GitHub Actions:** builds and tests on Linux, Windows, and macOS, and publishes releases from version tags.

---

## 🗂️ Project structure

```text
PC-Wellbeing/
├── app/                      Desktop app
│   ├── src/                  React interface: screens, components, charts
│   └── src-tauri/            Tauri shell: tray, commands, reminders, icons
├── crates/
│   ├── core/                 pcw-core: tracker, sessionizer, storage, reports
│   │   └── src/platform/     Focus, idle, background, and permissions per system
│   └── pcw-cli/              Command-line tracker and inspector
├── gnome-extension/          GNOME Shell extension that reports the focused app
├── kwin-script/              KWin script that reports the focused app on KDE Plasma
├── scripts/                  Helper scripts, such as installing the extension
├── docs/                     Installation guide and testing checklists
└── .github/                  CI, release workflow, and release notes
```

---

## 🚀 Build from source

### Prerequisites

- **Rust** from [rustup](https://rustup.rs/):
  ```sh
  curl --proto '=https' --tlsv1.2 https://sh.rustup.rs -sSf | sh
  ```
- **Node.js** LTS from [nodejs.org](https://nodejs.org/), which includes npm.
- **Tauri's system libraries.**
  On Debian and Ubuntu:
  ```sh
  sudo apt update
  sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
  ```
  For Fedora, Arch, and other distributions, see [Tauri's prerequisites](https://v2.tauri.app/start/prerequisites/#linux).
  On macOS, run `xcode-select --install` instead.
  On Windows, follow [Tauri's Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows).

### Run it

```sh
git clone https://github.com/Soumadip-Mishra/PC-Wellbeing.git
cd PC-Wellbeing
./scripts/install-gnome-extension.sh   # GNOME only
cd app
npm install
npm run tauri dev
```

On GNOME, if the script says enabling the extension failed, log out and back in, then run `gnome-extensions enable pc-wellbeing@local`.
On KDE Plasma, skip the script and click **Grant** on the KWin script card in the app instead; it installs the repository's copy and turns it on right away.
Without the extension or script, total screen time still records, but every app shows as "Unknown app".

The app opens its window and adds a tray icon.
Ubuntu and KDE Plasma show tray icons out of the box; stock GNOME needs an AppIndicator extension for them.

### Commands

| Command | Run from | What it does |
|---|---|---|
| `npm run tauri dev` | `app/` | Build and run the app, reloading on changes |
| `npm run tauri build` | `app/` | Build the installers for your system |
| `npm test` | `app/` | Run the Vitest test suite |
| `npm run typecheck` | `app/` | Run the TypeScript compiler without emitting files |
| `cargo test --workspace` | root | Run the Rust tests |
| `cargo clippy --workspace --all-targets -- -D warnings` | root | Run the Rust linter |

---

## ⌨️ Command-line tracker

`pcw-cli` records and prints the same data without the app, which helps when debugging tracking.
Run it from the repository root with `cargo run -p pcw-cli -- <command>`.

| Command | What it does |
|---|---|
| `track` | Record foreground and background time until you type `q` or press Ctrl+D |
| `today` | Show foreground and background time per app for a day |
| `spans` | Show the stored spans for a day |
| `exclude <app-id>` | Stop tracking an app |
| `include <app-id>` | Track an excluded app again |
| `cpu-report <file>` | Summarize a CPU log written by `track --cpu-log` |

| Option | What it does |
|---|---|
| `--db <path>` | Use another database file instead of the app's |
| `--date <YYYY-MM-DD>` | Pick the day for `today` and `spans` |
| `--titles` | Record window titles while tracking (off by default) |
| `--cpu-log <file>` | While tracking, append every app's CPU use to a CSV file |

Only one tracker records at a time.
The app waits while `pcw-cli track` is running and takes over when it stops.

---

## 🗺️ Roadmap

- [x] Screen time, background activity, app details, and week reports
- [x] Categories, break reminders, and the tray quick view
- [x] Linux, Windows, and macOS trackers
- [ ] Signed Windows and macOS releases
- [ ] Per-app data usage
- [ ] App timers
- [ ] Focus and bedtime modes

---

## 🙏 Credits

Built with [Tauri](https://v2.tauri.app/), [React](https://react.dev/), [Recharts](https://recharts.org/), [Tailwind CSS](https://tailwindcss.com/), and [SQLite](https://sqlite.org/).

---

## 📄 License

GPL-3.0-or-later.
See [LICENSE](LICENSE).
