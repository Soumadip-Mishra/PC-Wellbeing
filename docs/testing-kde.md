# Testing PC Wellbeing on KDE Plasma

Thank you for testing!
This checklist takes about an hour, most of it just using your computer as usual.
Tick each box, and note anything that looks wrong next to it.

You need KDE Plasma 6 on Wayland and the latest test build from the [Releases](https://github.com/Soumadip-Mishra/PC-Wellbeing/releases) page.
Pick the `.deb` on Debian, Ubuntu, KDE neon or Kubuntu, and the `.AppImage` on any other distribution.
**System Settings > About this System** shows your Plasma version and whether the session is Wayland ("Graphics Platform").

## When you report

Please send:

- Your distribution, Plasma version and graphics platform, from **System Settings > About this System**.
- Which file you installed, `.deb` or `.AppImage`.
- Which boxes failed, with what you expected and what happened.
- Screenshots of anything that looks wrong.
- The log file: **Settings > Your data > Export logs**.
  Logs never contain window titles.

Everything PC Wellbeing records stays on your computer; nothing is sent anywhere unless you send it yourself.

## 1. Install

- [ ] `.deb`: `sudo apt install ./PC.Wellbeing_*_amd64.deb` installs it, and **PC Wellbeing** is in the app launcher.
- [ ] `.AppImage`: after `chmod +x` (or **Properties > Permissions > Is executable** in Dolphin), double-clicking it starts PC Wellbeing.
  If it fails with an error about FUSE, follow [the FUSE note](install.md#other-distributions-appimage) and note it in your report.
- [ ] `.AppImage`: after the first start, **PC Wellbeing** is in the app launcher.
- [ ] PC Wellbeing opens on a Welcome screen, and its icon is in the system tray by the clock (possibly behind the **^** arrow).

## 2. First run

- [ ] The Calendar step shows your time zone, for example "Asia/Kolkata (GMT+05:30)".
- [ ] The Permissions step shows two cards: **KWin script** and **Start at login**.
- [ ] **Grant** on the KWin script turns it **Granted** within a few seconds, with no need to log out.
- [ ] **System Settings > Window Management > KWin Scripts** lists PC Wellbeing, switched on.
- [ ] **Grant** on Start at login turns it **Granted**.
- [ ] After **Done**, closing the window hides it, and the tray icon stays.

## 3. Screen time

Use your computer normally for 15 minutes: a browser, an editor or office app, Dolphin, Konsole, and System Settings.
If you have Flatpak apps, use one of them too.

- [ ] Today's ring total is close to the time you spent.
- [ ] Each app you used is in the list, with its real name (such as "Firefox" or "Dolphin") and its icon.
- [ ] No app shows as "Unknown app".
- [ ] Time in the app launcher, KRunner (**Alt+Space**) or a panel popup such as the clock or volume shows as a gray **System** row at the bottom.
- [ ] A file picker or other dialog counts for the app that opened it.
- [ ] The tray icon's menu shows today's total and the current app.
- [ ] Clicking an app opens its detail page with today's hours filled in.

## 4. Idle and locked

- [ ] Leave the computer without touching the mouse or keyboard for 6 minutes (the default idle limit is 5): that time is not added to screen time.
- [ ] Watch a fullscreen video in a browser or video player for 6 minutes without touching anything: that time **is** added, to that app.
- [ ] Lock the screen with **Meta+L** for 3 minutes, then unlock: the locked time is not added.
- [ ] If you can, switch to another user for a few minutes: that time is not added to your user.

## 5. Background

- [ ] Play music (Elisa, Spotify, or a browser tab) and switch to another app for a few minutes. Open the **Background** tab: the music app is listed with the sound icon.
- [ ] Run something busy in the background, for example a large download, a video export, or this in a Konsole window that you then minimize: `yes > /dev/null` (press **Ctrl+C** to stop it). The app shows on the Background tab with the CPU icon. A command in Konsole counts for Konsole.
- [ ] Apps that sit idle in the tray (Discord, Slack, Nextcloud) show little or no background time.
- [ ] Nothing counts as background while the screen is locked.

## 6. Break reminders

- [ ] In **Settings > Breaks**, set "Remind me after" to 1 min and keep using the computer: a Plasma notification appears.
- [ ] **Snooze** (in the app or the tray icon's menu) delays it; **Skip** dismisses it.
- [ ] Set the interval back to 60 min when done.

## 7. The KWin script

- [ ] Switch PC Wellbeing off in **System Settings > Window Management > KWin Scripts** and click **Apply**. Within about 10 seconds, new time shows as "Unknown app", and within 5 minutes, or after reopening Settings > Permissions, the KWin script card shows **Missing**.
- [ ] **Grant** on the card switches it back on, and apps show their names again within a few seconds.
- [ ] Log out and back in: the script is still on, and apps are tracked with no new **Grant**.

## 8. Start at login and the tray

- [ ] Log out and back in: PC Wellbeing starts in the tray without opening a window, and tracking starts within about 10 seconds.
- [ ] Opening PC Wellbeing again from the app launcher opens the existing window instead of a second copy.
- [ ] Closing the window keeps the tray icon, and time keeps counting.
- [ ] The tray icon is easy to see with both **Breeze Light** and **Breeze Dark** in **System Settings > Colors & Themes > Global Theme**.
- [ ] **Quit** from the tray icon's menu asks for confirmation, then closes the app.
- [ ] Turning off **Settings > General > Start at login** removes PC Wellbeing from **System Settings > Autostart**.
- [ ] `.AppImage`: move the file to another folder and start it from there: the app launcher entry still opens it, and Settings > Permissions asks you to turn Start at login on again.

## 9. Your data

- [ ] **Settings > Your data > Export > CSV** saves a file that opens in LibreOffice Calc with your apps and times.
- [ ] **Delete all data** erases the history; a minute later only new time appears.
- [ ] Uninstall PC Wellbeing (`sudo apt remove pc-wellbeing`, or delete the `.AppImage`), then install it again: your history is still there (it lives in `~/.local/share/pc-wellbeing`).

## 10. Anything else

- [ ] The window looks right with Breeze Light and Breeze Dark.
- [ ] Nothing slowed down your computer, and PC Wellbeing used little CPU in System Monitor.

Known limits of this test build:

- Only KDE Plasma 6 on Wayland is supported; Plasma 5 and X11 sessions are not tested.
- Browsers count as one app; time per website comes later.
- An app that KWin cannot match to a launcher entry shows under its window class, in category Other.
- A short program that starts and finishes within 5 seconds may not show as background CPU.
- Only the focused app counts as screen time, even with several displays.
