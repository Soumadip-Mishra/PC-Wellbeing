// Data shaping for the Recharts bar charts. Values are in minutes so axis
// ticks land on round numbers.

import type { HourUsage, WeekDay } from "./api";
import { CATEGORIES, type Category } from "./categories";
import { formatDuration, hourLabel, weekdayShort } from "./format";

const MINUTE = 60_000;

export function toMinutes(ms: number): number {
  return ms / MINUTE;
}

/**
 * Axis tick text for a value in minutes: "0", "30m", "1h", "1h30m". No
 * space, because Recharts wraps tick text at spaces.
 */
export function minutesTick(minutes: number): string {
  return minutes <= 0 ? "0" : formatDuration(minutes * MINUTE).replace(" ", "");
}

const STEPS = [5, 10, 15, 30, 60, 120, 180, 240, 360, 480];

/**
 * Round ticks from 0 that cover `maxMinutes` in at most four steps, so the
 * axis reads "0, 1h, 2h, 3h" rather than "0, 35m, 1h 10m".
 */
export function durationTicks(maxMinutes: number): number[] {
  const max = Math.max(maxMinutes, 1);
  const step = STEPS.find((s) => s * 4 >= max) ?? Math.ceil(max / 4 / 60) * 60;
  const ticks = [0];
  while ((ticks.at(-1) ?? 0) < max) ticks.push((ticks.at(-1) ?? 0) + step);
  return ticks;
}

/** The last of `keys` with a positive value: the one that gets the rounded top. */
export function topKey<K extends string>(row: Partial<Record<K, number>>, keys: readonly K[]): K | null {
  for (let i = keys.length - 1; i >= 0; i--) {
    const key = keys[i] as K;
    if ((row[key] ?? 0) > 0) return key;
  }
  return null;
}

export type HourBar = {
  key: number;
  label: string;
  foreground: number;
  background: number;
  top: "foreground" | "background" | null;
};

export function hourBars(hours: HourUsage[]): HourBar[] {
  return hours.map((h, i) => {
    const row = { foreground: toMinutes(h.foregroundMs), background: toMinutes(h.backgroundMs) };
    return { key: i, label: hourLabel(h.hour), ...row, top: topKey(row, ["foreground", "background"] as const) };
  });
}

export type WeekBar = Partial<Record<Category, number>> & {
  date: string;
  label: string;
  totalMs: number;
  /** After today, so there is nothing to open. */
  future: boolean;
  top: Category | null;
};

export function weekBars(days: WeekDay[], today: string): WeekBar[] {
  return days.map((day) => {
    const values: Partial<Record<Category, number>> = {};
    for (const { category, ms } of day.categories) values[category] = toMinutes(ms);
    return {
      ...values,
      date: day.date,
      label: weekdayShort(day.date),
      totalMs: day.totalMs,
      future: day.date > today,
      top: topKey(values, CATEGORIES),
    };
  });
}

/** Categories with any time in `days`, in category order, for the legend. */
export function categoriesIn(days: WeekDay[]): Category[] {
  const present = new Set(days.flatMap((d) => d.categories.filter((c) => c.ms > 0).map((c) => c.category)));
  return CATEGORIES.filter((c) => present.has(c));
}
