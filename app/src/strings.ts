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
    unsupported: "Tracking is not available on this system yet. Linux with GNOME comes first.",
  },

  loadError: (message: string) => `Could not load this day: ${message}`,
  loadErrorGeneric: (message: string) => `Could not load this screen: ${message}`,
  retry: "Try again",

  upcoming: {
    settings: {
      title: "Settings",
      body: "Break reminders, tracking options, your calendar and your data. Until then, tracking uses the defaults: idle after 5 minutes, and background apps count above 5% CPU.",
    },
    soon: "Coming in a later version",
  },
} as const;
