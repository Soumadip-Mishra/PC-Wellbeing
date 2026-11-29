// Every user-facing string in one place, ready for translation later.

export const strings = {
  appName: "PC Wellbeing",

  nav: {
    label: "Main",
    today: "Today",
    week: "Week",
    categories: "Categories",
    settings: "Settings",
  },

  date: {
    today: "Today",
    yesterday: "Yesterday",
    previousDay: "Previous day",
    nextDay: "Next day",
  },

  tabs: {
    label: "What to measure",
    screenTime: "Screen time",
    background: "Background",
  },

  ring: {
    label: (total: string) => `Screen time ${total}`,
    caption: "screen time",
    other: "Other",
    legend: "Top apps",
  },

  change: {
    same: (than: string) => `Same as ${than}`,
    more: (pct: number, than: string) => `${pct}% more than ${than}`,
    less: (pct: number, than: string) => `${pct}% less than ${than}`,
    thanTodaySoFar: "this time yesterday",
    thanDayBefore: "the day before",
    thanWeekSoFar: "this point last week",
    thanWeekBefore: "the week before",
  },

  categories: {
    productive: "Productive",
    communication: "Communication",
    social: "Social",
    entertainment: "Entertainment",
    browsing: "Browsing",
    utilities: "Utilities",
    other: "Other",
  },

  hours: {
    am: (h: number) => `${h} AM`,
    pm: (h: number) => `${h} PM`,
    range: (from: string, to: string) => `${from} - ${to}`,
  },

  detail: {
    back: "Back",
    category: "Category",
    useSuggested: "Use suggested category",
    foreground: "Screen time",
    background: "Background",
    sessions: "Sessions",
    longest: "Longest session",
    hourly: "By hour",
    hourlyLabel: (day: string) => `Screen time and background time by hour, ${day}`,
    week: "Last 7 days",
    weekLabel: "Screen time on each of the last 7 days",
    average: (value: string) => `Daily average ${value}`,
    averageLegend: "Daily average",
    exclude: "Don't track this app",
    excludeHelp:
      "Stops recording this app from now on, including anything it starts, such as a compiler run in a terminal. Past history stays.",
    noDetails: "This row has no app details.",
    saveError: (message: string) => `Could not save the change: ${message}`,
  },

  table: {
    hour: "Hour",
    day: "Day",
    total: "Total",
  },

  week: {
    thisWeek: "This week",
    lastWeek: "Last week",
    previous: "Previous week",
    next: "Next week",
    totalCaption: "screen time this week",
    average: (value: string) => `Daily average ${value}`,
    chartTitle: "Each day by category",
    chartLabel: "Screen time on each day of the week, stacked by category",
    openDay: (day: string, total: string) => `Open ${day}, ${total}`,
    topApps: "Top apps",
    mostActiveDay: "Most active day",
    peakHour: "Peak hour",
    none: "None yet",
    noScreenTime: "No screen time recorded this week.",
    noBackground: "No background activity this week.",
    backgroundIntro:
      "Each app's background time this week. Apps count on their own, so there is no total.",
  },

  categoryScreen: {
    intro:
      "Apps are sorted into categories automatically. Open a category to move an app; your choice always wins.",
    today: "Today",
    week: "Week",
    apps: (n: number) => (n === 1 ? "1 app" : `${n} apps`),
    noApps: "No apps in this category yet.",
    moveLabel: (app: string) => `Category for ${app}`,
    fixed: "Always Other",
  },

  list: {
    appsLabel: "Apps by screen time",
    backgroundLabel: "Apps active in the background",
    backgroundIntro:
      "Apps that kept working while you weren't looking at them, such as music or a long compile. Each app counts on its own, so there is no total.",
    noScreenTime: "No screen time recorded on this day.",
    noBackground: "No background activity on this day.",
  },

  reasons: {
    audio: "Audio",
    cpu: "CPU",
    net: "Network",
  },

  status: {
    otherTracker:
      "Another PC Wellbeing tracker, such as pcw-cli, is recording right now. This app takes over when it stops.",
    failed: (message: string) =>
      `Tracking stopped because of an error and restarts in 30 seconds. ${message}`,
    unsupported:
      "Tracking is not available on this system yet. It works on Linux with GNOME or KDE Plasma, Windows and macOS.",
  },

  loadError: (message: string) => `Could not load this day: ${message}`,
  loadErrorGeneric: (message: string) => `Could not load this screen: ${message}`,
  retry: "Try again",

  menu: {
    label: "More",
    pause: "Pause tracking for 1 hour",
    resume: "Resume tracking",
    quit: "Quit PC Wellbeing",
  },

  banners: {
    breakDue: (used: string) => `Time for a break. You have been at the screen for ${used}.`,
    breakHint: "Stand up, stretch and look into the distance for a few minutes.",
    snooze: (mins: number) => `Snooze ${mins} min`,
    skip: "Skip this break",
    paused: (time: string) => `Tracking is paused until ${time}. Nothing is recorded until then.`,
    resume: "Resume now",
    focusMissing:
      "PC Wellbeing can't see which app is in focus, so screen time is recorded as Unknown app. Check the permissions to fix it.",
    fix: "Open Permissions",
    actionError: (message: string) => `That didn't work: ${message}`,
  },

  settings: {
    breaks: "Breaks",
    breaksEnabled: "Break reminders",
    breaksHelp: "A reminder after continuous use. Five minutes away from the computer counts as a break.",
    interval: "Remind me after",
    snooze: "Snooze for",
    tracking: "Tracking",
    idle: "Idle after",
    idleHelp: "With no keyboard or mouse input for this long, time stops counting unless something is playing.",
    recordTitles: "Record window titles",
    recordTitlesHelp: "Titles stay on this computer and are never written to the log.",
    cpu: "Background CPU threshold",
    cpuHelp: "An app that is not in focus counts as active above this share of one CPU core.",
    pause: "Pause tracking",
    pauseHelp: "Nothing is recorded while paused, and break reminders wait.",
    pauseHour: "Pause for 1 hour",
    pausedUntil: (time: string) => `Paused until ${time}`,
    resume: "Resume",
    general: "General",
    startAtLogin: "Start at login",
    startAtLoginHelp: "Starts quietly in the tray or menu bar when you log in, so the whole day is tracked.",
    theme: "Theme",
    themes: { system: "System", light: "Light", dark: "Dark" },
    calendar: "Calendar",
    timeZone: "Time zone",
    dayStart: "Day starts at",
    dayStartHelp: "Late nights count toward the day before until this time.",
    weekStart: "Week starts on",
    calendarNote: "Changes apply from the start of next week, so past days and weeks stay as they are.",
    pending: (date: string) => `Your change applies from ${date}.`,
    permissions: "Permissions",
    permissionsIntro: "Checked again every 5 minutes, since system updates and settings can change them.",
    data: "Your data",
    dataIntro: "Everything stays on this computer. PC Wellbeing makes no network connections.",
    retention: "Keep history for",
    days: (n: number) => (n === 365 ? "1 year" : `${n} days`),
    export: "Export",
    exportHelp: "Every recorded span with its app, category and times.",
    exportCsv: "CSV",
    exportJson: "JSON",
    exportLogs: "Export logs",
    exportLogsHelp: "For reporting a problem. Logs never contain window titles.",
    saved: (path: string) => `Saved to ${path}`,
    deleteAll: "Delete all data",
    deleteHelp: "Erases your screen time and background history.",
    saveError: (message: string) => `Could not save the change: ${message}`,
    minutes: "min",
    percent: "%",
    decrease: (label: string) => `Less: ${label}`,
    increase: (label: string) => `More: ${label}`,
    weekdays: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
  },

  deleteDialog: {
    title: "Delete all data?",
    body: "This erases all recorded screen time and background history, and empties the log. It can't be undone. Your settings, categories and Don't track list are kept.",
    reset: "Also reset settings",
    resetHelp: "Settings, calendar, app categories and the Don't track list go back to their defaults.",
    confirm: "Delete everything",
    cancel: "Cancel",
    done: "All data deleted.",
  },

  permissions: {
    shellExtension: {
      title: "GNOME Shell extension",
      reason: "Lets PC Wellbeing see which app is in focus. Without it, screen time shows as Unknown app.",
    },
    kwinScript: {
      title: "KWin script",
      reason:
        "Lets PC Wellbeing see which app is in focus. Without it, screen time shows as Unknown app. It is listed in System Settings under Window Management > KWin Scripts.",
    },
    autostart: {
      title: "Start at login",
      reason: "Starts PC Wellbeing in the tray or menu bar when you log in, so the whole day is tracked.",
    },
    notifications: {
      title: "Notifications",
      reason: "Lets break reminders pop up as notifications. If they were turned off, Grant opens the system settings where they can be turned back on.",
    },
    windowTitles: {
      title: "Window titles",
      reason: "Lets PC Wellbeing read the focused window's title while Record window titles is on. macOS lists this under Accessibility; Grant opens System Settings, where PC Wellbeing can be switched on.",
    },
    status: { granted: "Granted", missing: "Missing", needsRelogin: "Needs re-login" },
    grant: "Grant",
    working: "Working...",
    relogin: "Log out and back in to finish turning it on.",
    error: (message: string) => `Could not grant it: ${message}`,
    noneNeeded: "Nothing extra is needed on this system.",
  },

  onboarding: {
    step: (n: number, total: number) => `Step ${n} of ${total}`,
    welcomeTitle: "Welcome to PC Wellbeing",
    welcomeBody: "See where your screen time goes, and get gentle reminders to take breaks.",
    privacy: [
      "Everything stays on this computer.",
      "No account, no network connections, no telemetry.",
      "Window titles are not recorded unless you turn them on.",
    ],
    calendarTitle: "Your calendar",
    calendarBody: "How your days and weeks are grouped. You can change this later in Settings.",
    permissionsTitle: "Permissions",
    permissionsBody: "PC Wellbeing works best with these. You can also grant them later in Settings.",
    noTray:
      "Your desktop has no tray, so closing the window minimizes it. Open PC Wellbeing again from the app launcher, and quit it from the menu at the top right.",
    doneTitle: "You're all set",
    doneBody:
      "Tracking has started. A break reminder comes after an hour of continuous use; you can change that in Settings.",
    next: "Continue",
    back: "Back",
    start: "Get started",
    finish: "Open PC Wellbeing",
    saveError: (message: string) => `Could not save: ${message}`,
  },
} as const;
