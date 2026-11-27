This is an **unsigned test build** for testers.
It is not a public release, and your operating system will warn you before running it.
If you are testing on Windows, please follow the [Windows testing checklist](https://github.com/Soumadip-Mishra/PC-Wellbeing/blob/main/docs/testing-windows.md) and report what you find.

## Install on Windows 10 or 11

1. Download the file ending in `-setup.exe`.
2. Run it.
   Windows SmartScreen says "Windows protected your PC" because the installer is not signed.
3. Click **More info**, then **Run anyway**.
4. The installer needs no administrator rights and installs for your user only.

## Install on Linux

- Debian and Ubuntu: download the `.deb` and run `sudo apt install ./<file>.deb`.
- Other distributions: download the `.AppImage`, run `chmod +x <file>.AppImage`, then start it.

Tracking on Linux needs GNOME 46 to 50 on Wayland.

## Your data

Everything stays on your computer: PC Wellbeing makes no network connections.
Uninstalling keeps your data; use **Settings > Your data > Delete all data** to erase it.
