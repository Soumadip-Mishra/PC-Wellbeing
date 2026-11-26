// Formatting for durations, changes and calendar dates. Dates are the
// `YYYY-MM-DD` strings of the user's calendar, so they are handled as plain
// dates in UTC and never shifted by the system time zone.

import { strings } from "../strings";

const MINUTE = 60_000;

/** "4h 12m", "2h", "48m", "<1m" or "0m". */
export function formatDuration(ms: number): string {
  if (ms <= 0) return "0m";
  if (ms < MINUTE) return "<1m";
  const minutes = Math.floor(ms / MINUTE);
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (h === 0) return `${m}m`;
  return m === 0 ? `${h}h` : `${h}h ${m}m`;
}

/** "3:45 PM" for UTC milliseconds `ms` in the IANA zone `timeZone`. */
export function clockTime(ms: number, timeZone: string): string {
  let format: Intl.DateTimeFormat;
  try {
    format = new Intl.DateTimeFormat("en-US", { hour: "numeric", minute: "2-digit", timeZone });
  } catch {
    format = new Intl.DateTimeFormat("en-US", { hour: "numeric", minute: "2-digit", timeZone: "UTC" });
  }
  return format.format(new Date(ms));
}

/** "4:00 AM" for minutes after midnight. */
export function minutesLabel(minutes: number): string {
  const h = Math.floor(minutes / 60) % 24;
  const m = minutes % 60;
  const hour12 = h % 12 === 0 ? 12 : h % 12;
  return `${hour12}:${String(m).padStart(2, "0")} ${h < 12 ? "AM" : "PM"}`;
}

/**
 * The change line under a total, such as "18% less than the day before", or
 * null when there is nothing to compare against.
 */
export function changeText(totalMs: number, comparisonMs: number, than: string): string | null {
  if (comparisonMs <= 0) return null;
  const pct = Math.round(((totalMs - comparisonMs) / comparisonMs) * 100);
  if (pct === 0) return strings.change.same(than);
  return pct > 0 ? strings.change.more(pct, than) : strings.change.less(-pct, than);
}

function parseDate(iso: string): Date {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(Date.UTC(y ?? 1970, (m ?? 1) - 1, d ?? 1));
}

/** `iso` moved by `days` calendar days. */
export function addDays(iso: string, days: number): string {
  const date = parseDate(iso);
  date.setUTCDate(date.getUTCDate() + days);
  return date.toISOString().slice(0, 10);
}

const dayFormat = new Intl.DateTimeFormat("en-GB", {
  weekday: "short",
  day: "numeric",
  month: "short",
  timeZone: "UTC",
});

/** "Today", "Yesterday" or a short date such as "Tue 24 Nov". */
export function dayLabel(iso: string, today: string): string {
  if (iso === today) return strings.date.today;
  if (iso === addDays(today, -1)) return strings.date.yesterday;
  return dayFormat.format(parseDate(iso)).replace(",", "");
}

const weekdayFormat = new Intl.DateTimeFormat("en-GB", { weekday: "short", timeZone: "UTC" });
const longWeekdayFormat = new Intl.DateTimeFormat("en-GB", { weekday: "long", timeZone: "UTC" });
const dayMonthFormat = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", timeZone: "UTC" });

/** "Mon". */
export function weekdayShort(iso: string): string {
  return weekdayFormat.format(parseDate(iso));
}

/** "Monday". */
export function weekdayLong(iso: string): string {
  return longWeekdayFormat.format(parseDate(iso));
}

/** "Monday 30 Nov". */
export function weekdayDate(iso: string): string {
  const date = parseDate(iso);
  return `${longWeekdayFormat.format(date)} ${dayMonthFormat.format(date)}`;
}

/**
 * "This week", "Last week", or the range such as "16-22 Nov" or
 * "30 Nov - 6 Dec" for a week running from `first` to `last`.
 */
export function weekLabel(first: string, last: string, today: string): string {
  if (first <= today && today <= last) return strings.week.thisWeek;
  if (last < today && addDays(last, 7) >= today) return strings.week.lastWeek;
  const a = parseDate(first);
  const b = parseDate(last);
  if (a.getUTCMonth() === b.getUTCMonth()) return `${a.getUTCDate()}-${dayMonthFormat.format(b)}`;
  return `${dayMonthFormat.format(a)} - ${dayMonthFormat.format(b)}`;
}

/** "4 AM", "12 PM", "12 AM" for midnight. */
export function hourLabel(hour: number): string {
  const h = ((hour % 24) + 24) % 24;
  const twelve = h % 12 === 0 ? 12 : h % 12;
  return h < 12 ? strings.hours.am(twelve) : strings.hours.pm(twelve);
}

/** "8 PM - 9 PM". */
export function hourRange(hour: number): string {
  return strings.hours.range(hourLabel(hour), hourLabel(hour + 1));
}
