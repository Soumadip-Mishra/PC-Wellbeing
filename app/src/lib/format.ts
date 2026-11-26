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

/**
 * The change line under the day's total, or null when there is nothing to
 * compare against.
 */
export function changeText(totalMs: number, comparisonMs: number, isToday: boolean): string | null {
  if (comparisonMs <= 0) return null;
  const than = isToday ? strings.change.thanTodaySoFar : strings.change.thanDayBefore;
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
