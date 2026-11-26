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
  retry: "Try again",

  upcoming: {
    week: {
      title: "Week",
      body: "Your week at a glance: the weekly total, a bar for each day by category, your top apps, and your most active day and hour.",
    },
    categories: {
      title: "Categories",
      body: "Apps grouped into Productive, Communication, Social, Entertainment, Browsing and more, guessed for you and easy to change.",
    },
    settings: {
      title: "Settings",
      body: "Break reminders, tracking options, your calendar and your data. Until then, tracking uses the defaults: idle after 5 minutes, and background apps count above 5% CPU.",
    },
    soon: "Coming in a later version",
  },
} as const;
