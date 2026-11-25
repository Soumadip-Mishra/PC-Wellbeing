# PC Wellbeing

A calm, local-first digital wellbeing app for laptops.
It shows where your screen time goes, separates foreground use from background activity, and nudges you to take breaks.

> Status: early development.
> Nothing is ready to install yet.

## Planned features

- **Screen time**: a daily ring and a ranked list of the apps you actually used.
- **Background activity**: apps that kept working while you weren't looking at them, such as music or a long compile.
- **Week report and categories**: trends over the week, grouped into Productive, Social, Entertainment and more.
- **Break reminders**: a gentle notification after a long stretch of continuous use.
- **Private by design**: everything stays on your computer, with no account, no telemetry and no network access.

Later releases plan per-app data usage, app timers, and focus and bedtime modes.

## Platforms

| OS | Status |
| --- | --- |
| Linux (GNOME on Wayland) | First target |
| Windows 10+ | Planned |
| macOS 13+ | Planned |

## Tech stack

- [Tauri v2](https://v2.tauri.app/) app with a Rust core
- React, TypeScript and Vite for the UI
- SQLite for local storage
- A small bundled GNOME Shell extension to read the focused window on Wayland

## Building from source

Build instructions will be added once the first milestone lands.

## License

PC Wellbeing is free software, licensed under the [GNU General Public License v3.0 or later](LICENSE).
