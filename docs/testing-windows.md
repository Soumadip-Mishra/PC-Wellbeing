# Testing PC Wellbeing on Windows

Thank you for testing!
This checklist takes about an hour, most of it just using your computer as usual.
Tick each box, and note anything that looks wrong next to it.

You need Windows 10 or 11 and the latest test build from the [Releases](https://github.com/Soumadip-Mishra/PC-Wellbeing/releases) page (the file ending in `-setup.exe`).

## When you report

Please send:

- Your Windows version: press **Win+R**, type `winver`, and press Enter.
- Which boxes failed, with what you expected and what happened.
- Screenshots of anything that looks wrong.
- The log file: **Settings > Your data > Export logs**.
  Logs never contain window titles.

Everything PC Wellbeing records stays on your computer; nothing is sent anywhere unless you send it yourself.

## 1. Install

- [ ] Running the installer shows "Windows protected your PC". **More info**, then **Run anyway**, starts it.
- [ ] The installer does not ask for an administrator password.
- [ ] PC Wellbeing opens on a Welcome screen after installing (or from the Start menu).

## 2. First run

- [ ] The Calendar step shows your time zone, for example "Asia/Kolkata (GMT+05:30)".
- [ ] The Permissions step shows two cards: **Notifications** and **Start at login**.
- [ ] Notifications shows **Granted** (unless you turned notifications off in Windows before).
- [ ] **Grant** on Start at login turns it **Granted**.
- [ ] After **Done**, a PC Wellbeing icon is in the tray (the area by the clock, possibly behind the **^** arrow).

## 3. Screen time

Use your computer normally for 15 minutes: a browser, an editor or Office app, File Explorer, and one app from the Microsoft Store such as Calculator, Settings, or Photos.

- [ ] Today's ring total is close to the time you spent.
- [ ] Each app you used is in the list, with its real name (such as "Google Chrome", not `chrome`) and its icon.
- [ ] Calculator, Settings or Photos shows under its own name, not as "Windows app" or "Unknown app".
- [ ] Time in the Start menu, search, the taskbar, or on the desktop shows as a gray **System** row at the bottom.
- [ ] The tray icon's menu shows today's total and the current app.
- [ ] Clicking an app opens its detail page with today's hours filled in.

## 4. Idle and locked

- [ ] Leave the computer without touching the mouse or keyboard for 6 minutes (the default idle limit is 5): that time is not added to screen time.
- [ ] Watch a video with sound for 6 minutes without touching anything: that time **is** added, to the video app.
- [ ] Lock the computer with **Win+L** for 3 minutes, then unlock: the locked time is not added.
- [ ] If you can, sign in as another user (Switch user) for a few minutes: that time is not added to your user.

## 5. Background

- [ ] Play music (Spotify, a browser tab, or Media Player) and switch to another app for a few minutes. Open the **Background** tab: the music app is listed with the sound icon.
- [ ] Run something busy in the background, for example a large download, a video export, or this in a minimized PowerShell window: `while ($true) {}` (close the window to stop it). The app shows on the Background tab with the CPU icon. A PowerShell loop counts for the terminal app it runs in, such as Windows Terminal.
- [ ] Apps that sit idle in the tray (Discord, Teams, OneDrive) show little or no background time.
- [ ] Nothing counts as background while the computer is locked.

## 6. Break reminders

- [ ] In **Settings > Breaks**, set "Remind me after" to 1 min and keep using the computer: a Windows notification appears.
- [ ] **Snooze** in the notification (or the app) delays it; **Skip** dismisses it.
- [ ] Turn notifications off for PC Wellbeing in Windows **Settings > System > Notifications**. Within 5 minutes, or after reopening Settings > Permissions, the Notifications card shows **Missing**, and **Grant** opens the Windows notification settings.
- [ ] Set the interval back to 60 min when done.

## 7. Start at login and the tray

- [ ] Sign out and back in: PC Wellbeing starts in the tray without opening a window, and tracking starts within about 10 seconds.
- [ ] Starting PC Wellbeing again from the Start menu opens the existing window instead of a second copy.
- [ ] Closing the window with **X** keeps the tray icon, and time keeps counting.
- [ ] **Quit** from the tray menu asks for confirmation, then closes the app.
- [ ] In Task Manager > **Startup apps**, disable PC Wellbeing: Settings > Permissions shows Start at login as **Missing**. **Grant** turns it **Granted** again and Task Manager shows it enabled.
- [ ] Turning off **Settings > General > Start at login** removes it from Task Manager's Startup apps.

## 8. Your data

- [ ] **Settings > Your data > Export > CSV** saves a file that opens in Excel with your apps and times.
- [ ] **Delete all data** erases the history; a minute later only new time appears.
- [ ] Uninstall PC Wellbeing from **Settings > Apps**, then install it again: your history is still there (it lives in `%LOCALAPPDATA%\pc-wellbeing`).

## 9. Anything else

- [ ] The window looks right in Windows light and dark mode, and at 125% or 150% display scaling.
- [ ] Nothing slowed down your computer, and PC Wellbeing used little CPU in Task Manager.

Known limits of this test build:

- Browsers count as one app; time per website comes later.
- A short program that starts and finishes within 5 seconds may not show as background CPU.
- Only the focused window counts as screen time, even with several monitors.
