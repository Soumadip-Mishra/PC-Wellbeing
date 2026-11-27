This is an **unsigned test build** for testers.
It is not a public release, and your operating system will warn you before running it.
If you are testing, please follow the checklist for your system and report what you find: [Windows](https://github.com/Soumadip-Mishra/PC-Wellbeing/blob/main/docs/testing-windows.md) or [macOS](https://github.com/Soumadip-Mishra/PC-Wellbeing/blob/main/docs/testing-macos.md).

## Install on Windows 10 or 11

1. Download the file ending in `-setup.exe`.
2. Run it.
   Windows SmartScreen says "Windows protected your PC" because the installer is not signed.
3. Click **More info**, then **Run anyway**.
4. The installer needs no administrator rights and installs for your user only.

## Install on macOS 13 or later

1. Download the `.dmg` for your Mac: `aarch64` for Apple silicon (M1 and later), `x64` for Intel.
2. Open it and drag PC Wellbeing to **Applications**.
3. Open PC Wellbeing. macOS blocks it the first time because it is not signed.
4. On macOS 15 or later, open **System Settings > Privacy & Security** and click **Open Anyway**.
   On macOS 13 or 14, right-click the app, choose **Open**, then **Open** again.

## Install on Linux

- Debian and Ubuntu: download the `.deb` and run `sudo apt install ./<file>.deb`.
- Other distributions: download the `.AppImage`, run `chmod +x <file>.AppImage`, then start it.

Tracking on Linux needs GNOME 46 to 50 on Wayland.

## Your data

Everything stays on your computer: PC Wellbeing makes no network connections.
Uninstalling keeps your data; use **Settings > Your data > Delete all data** to erase it.
