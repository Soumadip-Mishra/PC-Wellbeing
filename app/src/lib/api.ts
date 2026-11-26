// Typed wrappers around the Rust commands in src-tauri/src/commands.rs.

import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { Category } from "./categories";

export type AppKind = "app" | "system" | "unknown";
export type Reason = "audio" | "cpu" | "net";

export interface AppRow {
  appId: string;
  name: string;
  ms: number;
  kind: AppKind;
  category: Category;
}

export interface BackgroundRow {
  appId: string;
  name: string;
  ms: number;
  reasons: Reason[];
  category: Category;
}

export interface DayReport {
  /** `YYYY-MM-DD` in the user's calendar. */
  date: string;
  today: string;
  firstDay: string | null;
  foregroundTotalMs: number;
  /** The day before, up to the same point in the day when `date` is today. */
  comparisonMs: number;
  /** Largest first, with the System row last. */
  foreground: AppRow[];
  background: BackgroundRow[];
}

export interface HourUsage {
  /** Local clock hour, 0 to 23, starting at the day start. */
  hour: number;
  foregroundMs: number;
  backgroundMs: number;
}

export interface DayTotal {
  date: string;
  ms: number;
}

export interface AppDetail {
  appId: string;
  name: string;
  kind: AppKind;
  category: Category;
  /** Whether the user picked the category rather than the guess. */
  userSet: boolean;
  excluded: boolean;
  date: string;
  today: string;
  firstDay: string | null;
  foregroundMs: number;
  backgroundMs: number;
  sessions: number;
  longestSessionMs: number;
  hours: HourUsage[];
  /** The 7 days ending with `date`, oldest first. */
  days: DayTotal[];
  dailyAverageMs: number;
}

export interface CategoryTime {
  category: Category;
  ms: number;
}

export interface WeekDay {
  date: string;
  totalMs: number;
  /** In category order, without zeros. */
  categories: CategoryTime[];
}

export interface WeekReport {
  startDate: string;
  today: string;
  firstDay: string | null;
  totalMs: number;
  dailyAverageMs: number;
  /** Last week, up to the same point in the week for the current week. */
  comparisonMs: number;
  days: WeekDay[];
  topApps: AppRow[];
  mostActiveDay: string | null;
  peakHour: number | null;
  background: BackgroundRow[];
}

export interface CategoryApp {
  appId: string;
  name: string;
  kind: AppKind;
  userSet: boolean;
  weekMs: number;
}

export interface CategorySummary {
  category: Category;
  todayMs: number;
  weekMs: number;
  apps: CategoryApp[];
}

export type TrackerStatus =
  | { state: "starting" }
  | { state: "running" }
  | { state: "otherTracker" }
  | { state: "failed"; message: string }
  | { state: "unsupported" };

/** The report for `date`, or for today when `date` is null. */
export function dayReport(date: string | null): Promise<DayReport> {
  return invoke<DayReport>("day_report", { date });
}

/** One app on `date`, or today when `date` is null. */
export function appDetail(appId: string, date: string | null): Promise<AppDetail> {
  return invoke<AppDetail>("app_detail", { appId, date });
}

/** The week containing `date`, or this week when `date` is null. */
export function weekReport(date: string | null): Promise<WeekReport> {
  return invoke<WeekReport>("week_report", { date });
}

export function categoriesReport(): Promise<CategorySummary[]> {
  return invoke<CategorySummary[]>("categories_report");
}

/** Moves an app to `category`, or back to its suggested one with null. */
export function setAppCategory(appId: string, category: Category | null): Promise<void> {
  return invoke("set_app_category", { appId, category });
}

export function setAppExcluded(appId: string, excluded: boolean): Promise<void> {
  return invoke("set_app_excluded", { appId, excluded });
}

export function trackerStatus(): Promise<TrackerStatus> {
  return invoke<TrackerStatus>("tracker_status");
}

/** URL of an app's icon, served by the `appicon` protocol. */
export function iconUrl(appId: string): string {
  return convertFileSrc(appId, "appicon");
}
