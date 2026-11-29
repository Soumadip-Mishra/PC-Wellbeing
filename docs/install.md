# Installing PC Wellbeing

This guide covers installing PC Wellbeing, setting it up on first run, updating it, and removing it.
Builds are on the [Releases](https://github.com/Soumadip-Mishra/PC-Wellbeing/releases) page.

> PC Wellbeing is in early development.
> Current builds are unsigned test builds, so your system warns you before running them.
> The steps below show how to get past each warning.

## Contents

- [Which file to download](#which-file-to-download)
- [Windows](#windows)
- [macOS](#macos)
- [Linux](#linux)
- [First run](#first-run)
- [Updating](#updating)
- [Uninstalling](#uninstalling)
- [Troubleshooting](#troubleshooting)

## Which file to download

GitHub replaces spaces in file names with dots, so a downloaded file starts with `PC.Wellbeing_`.

| System | File | Needs |
|---|---|---|
| Windows | `PC.Wellbeing_<version>_x64-setup.exe` | Windows 10 or 11 |
| macOS on Apple silicon (M1 and later) | `PC.Wellbeing_<version>_aarch64.dmg` | macOS 13 or later |
| macOS on Intel | `PC.Wellbeing_<version>_x64.dmg` | macOS 13 or later |
| Debian, Ubuntu and their derivatives | `PC.Wellbeing_<version>_amd64.deb` | GNOME 46 to 50 or KDE Plasma 6, on Wayland |
| Other Linux distributions | `PC.Wellbeing_<version>_amd64.AppImage` | GNOME 46 to 50 or KDE Plasma 6, on Wayland |

The `.app.tar.gz` files are not needed to install; use the `.dmg` on macOS.
To check which Mac you have, open the Apple menu > **About This Mac**: "Chip: Apple M..." is Apple silicon, "Processor: Intel" is Intel.

## Windows

1. Download the file ending in `-setup.exe`.
2. Run it.
   SmartScreen says "Windows protected your PC" because the installer is not signed.
3. Click **More info**, then **Run anyway**.
4. Follow the installer.
   It installs for your user only and does not ask for an administrator password.
5. PC Wellbeing opens on its Welcome screen; continue with [First run](#first-run).

Later, open it from the Start menu.
While it runs, its icon is in the tray by the clock, possibly behind the **^** arrow.

## macOS

1. Download the `.dmg` for your Mac (see [Which file to download](#which-file-to-download)).
2. Open it and drag **PC Wellbeing** onto **Applications**.
3. Open PC Wellbeing from Applications.
   macOS blocks the first launch because the app is not signed.
4. Allow it:
   - On macOS 15 or later, open **System Settings > Privacy & Security**, scroll down, and click **Open Anyway**.
   - On macOS 13 or 14, right-click the app in Applications, choose **Open**, then **Open** again.
5. PC Wellbeing opens on its Welcome screen; continue with [First run](#first-run).

If macOS says the app "is damaged and can't be opened", run this in Terminal, then open it again:

```sh
xattr -dr com.apple.quarantine "/Applications/PC Wellbeing.app"
```

While it runs, its icon is in the menu bar at the top right.
It also shows in the Dock while its window is open.

## Linux

PC Wellbeing tracks apps on GNOME 46 to 50 and on KDE Plasma 6, on Wayland.
The same `.deb` and `.AppImage` work on both desktops.
On other desktops it opens, but cannot see which app is in focus.

### Debian and Ubuntu (.deb)

1. Download the `.deb`.
2. Install it from the folder you downloaded it to:
   ```sh
   sudo apt install ./PC.Wellbeing_*_amd64.deb
   ```
3. Open **PC Wellbeing** from the app grid and continue with [First run](#first-run).

### Other distributions (.AppImage)

An AppImage is a single file that runs without installing anything system-wide.

1. Download the `.AppImage` and move it where you want to keep it, for example `~/Applications`.
   Keep it there: the app menu entry and Start at login both point at this place.
2. Make it executable and start it:
   ```sh
   chmod +x ~/Applications/PC.Wellbeing_*_amd64.AppImage
   ~/Applications/PC.Wellbeing_*_amd64.AppImage
   ```
   You can also right-click the file in Files, choose **Properties**, turn on **Executable as Program**, then double-click it.
3. Continue with [First run](#first-run).

On its first start, the AppImage adds **PC Wellbeing** to your app grid, so you can open it from there afterwards.
If you move the AppImage, start it once from its new place: the app grid entry follows it, and you turn **Start at login** on again in Settings > Permissions.
If you delete the AppImage, its app grid entry disappears.

If it does not start and the error mentions FUSE, install the FUSE 2 library:

```sh
# Ubuntu 24.04 and later
sudo apt install libfuse2t64
# Ubuntu 22.04 and other Debian-based systems
sudo apt install libfuse2
```

Do not install the package called `fuse`, which can remove parts of your desktop.

### Tray icon

Ubuntu and KDE Plasma show tray icons out of the box.
Stock GNOME (Fedora, Arch and others) needs the AppIndicator extension, for example "AppIndicator and KStatusNotifierItem Support" from [extensions.gnome.org](https://extensions.gnome.org/).
Without a tray, closing the window minimizes it instead of hiding it, and you quit from the menu at the top right of the window.

## First run

PC Wellbeing opens a short setup with four steps.

1. **Welcome.**
2. **Your calendar.**
   Check your time zone, the time your day starts (late nights count toward the day before until then), and the day your week starts on.
   You can change this later in Settings > Calendar.
3. **Permissions.**
   Click **Grant** on each card.
   Nothing here blocks the app; a missing permission only limits what is recorded.
4. **Done.**
   Click **Open PC Wellbeing** to see today's screen time.

Closing the window keeps PC Wellbeing tracking in the tray (the menu bar on macOS).
To stop it, choose **Quit** from the tray icon's menu, or from the menu at the top right of the window.

The permissions differ by system:

| System | Permission | What it does |
|---|---|---|
| Linux (GNOME) | **GNOME Shell extension** | Lets PC Wellbeing see which app is in focus. Without it, screen time shows as "Unknown app". |
| Linux (KDE Plasma) | **KWin script** | Lets PC Wellbeing see which app is in focus. Without it, screen time shows as "Unknown app". |
| All | **Start at login** | Starts PC Wellbeing quietly in the tray when you log in, so the whole day is tracked. |
| Windows, macOS | **Notifications** | Lets break reminders pop up. If they were turned off, **Grant** opens the system settings. |
| macOS | **Window titles** | Only listed while **Record window titles** is on. macOS calls this Accessibility; **Grant** opens System Settings, where you switch PC Wellbeing on. |

On GNOME, the GNOME Shell extension card usually shows **Needs re-login** after **Grant**.
GNOME only loads new extensions when you log in, so log out and back in once to finish.

On KDE Plasma, the KWin script turns on right away, with no need to log out.
It is listed in **System Settings > Window Management > KWin Scripts** as PC Wellbeing; turning it off there stops PC Wellbeing from seeing the focused app.

On macOS, **Start at login** may open **System Settings > General > Login Items**, where you switch PC Wellbeing on.

You can see and change all of these later in **Settings > Permissions**, which checks them again every 5 minutes.

## Updating

There is no automatic updater yet.
Your data and settings are kept when you update.

1. Quit PC Wellbeing first: open the tray icon (the menu bar icon on macOS) and choose **Quit**.
   If it is still running, opening the new version only brings the old window back.
2. Install the new version:
   - **Windows:** run the new `-setup.exe`.
   - **macOS:** drag the new app onto Applications and choose **Replace**.
   - **Debian and Ubuntu:** `sudo apt install ./PC.Wellbeing_*_amd64.deb` with the new file.
   - **AppImage:** replace the old file with the new one in the same folder.
     If the new file has a different name, start it once, then turn **Start at login** on again in Settings > Permissions.
3. Open PC Wellbeing again.

## Uninstalling

Uninstalling keeps your recorded data.
To erase it as well, use **Settings > Your data > Delete all data** before you uninstall, or delete the data folder afterwards.
Turn off **Start at login** in Settings > Permissions first, so nothing tries to start the removed app at login.

### Windows

1. Quit PC Wellbeing from the tray.
2. Open **Settings > Apps > Installed apps**, find **PC Wellbeing**, and choose **Uninstall**.
3. To remove your data, delete `%LOCALAPPDATA%\pc-wellbeing`.

### macOS

1. Quit PC Wellbeing from the menu bar.
2. Drag **PC Wellbeing** from Applications to the Trash.
3. To remove your data, delete `~/Library/Application Support/pc-wellbeing`.

### Debian and Ubuntu

1. Quit PC Wellbeing from the tray.
2. Remove the package:
   ```sh
   sudo apt remove pc-wellbeing
   ```
3. Remove what PC Wellbeing set up for your user:
   ```sh
   rm -f ~/.config/autostart/io.github.soumadipmishra.PCWellbeing.desktop
   ```
   Then remove the focus helper for your desktop, see [Removing the focus helper](#removing-the-focus-helper).
4. To remove your data, delete `~/.local/share/pc-wellbeing`.

### AppImage

1. Quit PC Wellbeing from the tray.
2. Delete the `.AppImage` file.
3. Remove what PC Wellbeing set up for your user:
   ```sh
   rm -f ~/.config/autostart/io.github.soumadipmishra.PCWellbeing.desktop
   rm -f ~/.local/share/applications/io.github.soumadipmishra.PCWellbeing.desktop
   rm -f ~/.local/share/icons/hicolor/256x256/apps/io.github.soumadipmishra.PCWellbeing.png
   ```
   Then remove the focus helper for your desktop, see [Removing the focus helper](#removing-the-focus-helper).
4. To remove your data, delete `~/.local/share/pc-wellbeing`.

### Removing the focus helper

On GNOME, remove the Shell extension:

```sh
gnome-extensions uninstall pc-wellbeing@local
```

On KDE Plasma, turn the KWin script off and delete it:

```sh
kwriteconfig6 --file kwinrc --group Plugins --key pc-wellbeingEnabled --delete
qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.unloadScript pc-wellbeing
rm -r ~/.local/share/kwin/scripts/pc-wellbeing
```

## Troubleshooting

**Every app shows as "Unknown app" (Linux).**
The focus helper is not running.
On GNOME, open **Settings > Permissions**, click **Grant** on the GNOME Shell extension, and log out and back in if it says **Needs re-login**.
To check it from a terminal, run `gnome-extensions info pc-wellbeing@local`; its state should be `ACTIVE`.
On KDE Plasma, click **Grant** on the KWin script, and check that PC Wellbeing is turned on in **System Settings > Window Management > KWin Scripts**.
To check it from a terminal, run `qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.isScriptLoaded pc-wellbeing`; it should print `true`.

**Opening PC Wellbeing does nothing, or shows an old window.**
It is already running in the tray.
Click the tray icon, or quit it from there and open it again.

**There is no tray icon.**
On Windows, look behind the **^** arrow by the clock.
On Linux, see [Tray icon](#tray-icon).

**Break reminders never appear.**
Check **Notifications** in Settings > Permissions, and that Do Not Disturb or Focus is off.

**Something else is wrong.**
Export the log file from **Settings > Your data > Export logs** and attach it to an [issue](https://github.com/Soumadip-Mishra/PC-Wellbeing/issues), with your system version and what you expected to happen.
Logs never contain window titles.

## Your data

Everything stays on your computer: PC Wellbeing makes no network connections and has no account.

| System | Data folder |
|---|---|
| Windows | `%LOCALAPPDATA%\pc-wellbeing` |
| macOS | `~/Library/Application Support/pc-wellbeing` |
| Linux | `~/.local/share/pc-wellbeing` (or `$XDG_DATA_HOME/pc-wellbeing`) |
