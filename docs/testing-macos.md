# Testing PC Wellbeing on macOS

Thank you for testing!
This checklist takes about an hour, most of it just using your Mac as usual.
Tick each box, and note anything that looks wrong next to it.

You need macOS 13 Ventura or later and the latest test build from the [Releases](https://github.com/Soumadip-Mishra/PC-Wellbeing/releases) page.
Pick the `.dmg` that matches your Mac: `aarch64` for Apple silicon (M1 and later), `x64` for Intel.
**Apple menu > About This Mac** shows which one you have.

## When you report

Please send:

- Your macOS version and Mac type, from **Apple menu > About This Mac**.
- Which boxes failed, with what you expected and what happened.
- Screenshots of anything that looks wrong.
- The log file: **Settings > Your data > Export logs**.
  Logs never contain window titles.

Everything PC Wellbeing records stays on your Mac; nothing is sent anywhere unless you send it yourself.

## 1. Install

- [ ] Opening the `.dmg` shows PC Wellbeing; dragging it to **Applications** copies it.
- [ ] The first launch from Applications is blocked because the test build is not signed.
  On macOS 15 or later, open **System Settings > Privacy & Security**, scroll down, and click **Open Anyway**.
  On macOS 13 or 14, right-click the app, choose **Open**, then **Open** again.
- [ ] If macOS says the app "is damaged and can't be opened", run this in Terminal, then open it again, and note it in your report:
  `xattr -dr com.apple.quarantine "/Applications/PC Wellbeing.app"`
- [ ] PC Wellbeing opens on a Welcome screen, with its icon in the Dock and in the menu bar at the top right.

## 2. First run

- [ ] The Calendar step shows your time zone, for example "Asia/Kolkata (GMT+05:30)".
- [ ] The Permissions step shows two cards: **Notifications** and **Start at login**.
- [ ] **Grant** on Notifications shows the macOS prompt; **Allow** turns the card **Granted**.
- [ ] **Grant** on Start at login turns it **Granted**.
  macOS may show a "Login Items added" notification; that is expected.
- [ ] After **Done**, closing the window with the red button removes the Dock icon, and the menu bar icon stays.

## 3. Screen time

Use your Mac normally for 15 minutes: a browser, an editor or Office app, Finder, and an Apple app such as Notes, Music, or System Settings.

- [ ] Today's ring total is close to the time you spent.
- [ ] Each app you used is in the list, with its real name (such as "Google Chrome") and its icon.
- [ ] Time in Mission Control, Spotlight, Launchpad or Control Center shows as a gray **System** row at the bottom.
- [ ] The menu bar icon's menu shows today's total and the current app.
- [ ] Clicking an app opens its detail page with today's hours filled in.

## 4. Idle and locked

- [ ] Leave the Mac without touching the mouse, trackpad or keyboard for 6 minutes (the default idle limit is 5): that time is not added to screen time.
- [ ] Watch a video with sound for 6 minutes without touching anything: that time **is** added, to the video app (macOS 14 or later).
- [ ] Lock the screen with **Control+Command+Q** for 3 minutes, then unlock: the locked time is not added.
- [ ] If you can, switch to another user with fast user switching for a few minutes: that time is not added to your user.

## 5. Background

- [ ] Play music (Spotify, Music, or a browser tab) and switch to another app for a few minutes. Open the **Background** tab: the music app is listed with the sound icon (macOS 14 or later; on macOS 13 audio is not detected).
- [ ] Run something busy in the background, for example a large download, a video export, or this in a Terminal window that you then hide: `yes > /dev/null` (press **Control+C** to stop it). The app shows on the Background tab with the CPU icon. A command in Terminal counts for Terminal.
- [ ] Apps that sit idle in the menu bar (Discord, Slack, Dropbox) show little or no background time.
- [ ] Nothing counts as background while the screen is locked.

## 6. Break reminders

- [ ] In **Settings > Breaks**, set "Remind me after" to 1 min and keep using the Mac: a notification appears.
- [ ] **Snooze** (in the app or the menu bar icon's menu) delays it; **Skip** dismisses it.
- [ ] Turn notifications off for PC Wellbeing in **System Settings > Notifications**. Within 5 minutes, or after reopening Settings > Permissions, the Notifications card shows **Missing**, and **Grant** opens the notification settings.
- [ ] Set the interval back to 60 min when done.

## 7. Window titles (optional)

- [ ] In **Settings > Tracking**, turn on **Record window titles**: a **Window titles** card appears under Settings > Permissions.
- [ ] **Grant** opens **System Settings > Privacy & Security > Accessibility**. Switching PC Wellbeing on there turns the card **Granted** within a few seconds.
- [ ] Turning **Record window titles** off again hides the card.

## 8. Start at login and the menu bar

- [ ] Log out and back in: PC Wellbeing starts in the menu bar without opening a window or a Dock icon, and tracking starts within about 10 seconds.
- [ ] Opening PC Wellbeing again from Applications or Launchpad opens the existing window instead of a second copy.
- [ ] Closing the window keeps the menu bar icon, and time keeps counting.
- [ ] **Quit** from the menu bar icon's menu asks for confirmation, then closes the app.
- [ ] In **System Settings > General > Login Items**, switch PC Wellbeing off under **Allow in the Background**: Settings > Permissions shows Start at login as **Missing**, and **Grant** opens Login Items.
- [ ] Turning off **Settings > General > Start at login** removes PC Wellbeing from Login Items.

## 9. Your data

- [ ] **Settings > Your data > Export > CSV** saves a file that opens in Numbers or Excel with your apps and times.
- [ ] **Delete all data** erases the history; a minute later only new time appears.
- [ ] Move PC Wellbeing to the Bin, then install it again: your history is still there (it lives in `~/Library/Application Support/pc-wellbeing`).

## 10. Anything else

- [ ] The window looks right in macOS light and dark mode.
- [ ] Nothing slowed down your Mac, and PC Wellbeing used little CPU in Activity Monitor.

Known limits of this test build:

- Browsers count as one app; time per website comes later.
- Safari's audio comes from a shared system process, so music or video in Safari may not show on the Background tab.
- Audio is only detected on macOS 14 or later.
- A short program that starts and finishes within 5 seconds may not show as background CPU.
- Only the frontmost app counts as screen time, even with several displays.
- Each new test build may ask for Notifications and Accessibility again, because unsigned builds look like a new app to macOS.
