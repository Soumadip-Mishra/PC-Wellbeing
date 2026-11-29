// Typed wrappers around the Rust commands in src-tauri/src/commands.rs.

import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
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

export type BreakView =
  | { state: "off" }
  | { state: "paused" }
  | { state: "counting"; usedMins: number; nextInMins: number }
  | { state: "due"; usedMins: number; snoozeMins: number };

export interface CurrentApp {
  appId: string;
  name: string;
  todayMins: number;
}

/** What the tracker reports about right now; sent as the `live` event on every change. */
export interface Live {
  tracker: TrackerStatus;
  /** UTC milliseconds while tracking is paused. */
  pausedUntil: number | null;
  /** The focus source (the GNOME extension or KWin script on Linux) fails, so apps show as Unknown app. */
  focusMissing: boolean;
  breaks: BreakView;
  current: CurrentApp | null;
  todayMins: number;
  timeZone: string;
}

export type Theme = "system" | "light" | "dark";

export interface Settings {
  breaksEnabled: boolean;
  breakIntervalMins: number;
  snoozeMins: number;
  idleMins: number;
  recordTitles: boolean;
  cpuPercent: number;
  theme: Theme;
  retentionDays: number;
}

export interface CalendarConfig {
  timeZone: string;
  /** Such as "Asia/Kolkata (GMT+05:30)". */
  zoneLabel: string;
  dayStartMinutes: number;
  /** 0 for Monday to 6 for Sunday. */
  weekStart: number;
}

export interface CalendarSettings {
  current: CalendarConfig;
  /** A change that applies from the start of next week. */
  pending: { effectiveDate: string; config: CalendarConfig } | null;
}

export interface Zone {
  name: string;
  label: string;
}

export type PermissionId = "shellExtension" | "kwinScript" | "autostart" | "notifications" | "windowTitles";
export type PermissionStatus = "granted" | "missing" | "needsRelogin";

export interface Permission {
  id: PermissionId;
  status: PermissionStatus;
}

export interface Onboarding {
  done: boolean;
  hasTray: boolean;
}

export type ExportFormat = "csv" | "json";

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

export function liveStatus(): Promise<Live> {
  return invoke<Live>("live_status");
}

/** Calls `handler` with every new snapshot; returns a function that stops listening. */
export function onLive(handler: (live: Live) => void): Promise<UnlistenFn> {
  return listen<Live>("live", (event) => handler(event.payload));
}

export function getSettings(): Promise<Settings> {
  return invoke<Settings>("get_settings");
}

export function saveSettings(settings: Settings): Promise<void> {
  return invoke("save_settings", { settings });
}

/** Pauses tracking for `minutes`, or resumes it with null. */
export function pauseTracking(minutes: number | null): Promise<void> {
  return invoke("pause_tracking", { minutes });
}

export function snoozeBreak(): Promise<void> {
  return invoke("snooze_break");
}

export function skipBreak(): Promise<void> {
  return invoke("skip_break");
}

export function calendarSettings(): Promise<CalendarSettings> {
  return invoke<CalendarSettings>("calendar_settings");
}

export function timeZones(): Promise<Zone[]> {
  return invoke<Zone[]>("time_zones");
}

/** Applies to all time during setup, otherwise from the start of next week. */
export function saveCalendar(timeZone: string, dayStartMinutes: number, weekStart: number): Promise<CalendarSettings> {
  return invoke<CalendarSettings>("save_calendar", { timeZone, dayStartMinutes, weekStart });
}

export function permissions(): Promise<Permission[]> {
  return invoke<Permission[]>("permissions");
}

export function grantPermission(id: PermissionId): Promise<Permission> {
  return invoke<Permission>("grant_permission", { id });
}

export function setStartAtLogin(enabled: boolean): Promise<Permission> {
  return invoke<Permission>("set_start_at_login", { enabled });
}

export function onboardingStatus(): Promise<Onboarding> {
  return invoke<Onboarding>("onboarding_status");
}

export function finishOnboarding(): Promise<void> {
  return invoke("finish_onboarding");
}

/** Asks where to save; resolves to the saved path, or null when cancelled. */
export function exportData(format: ExportFormat): Promise<string | null> {
  return invoke<string | null>("export_data", { format });
}

export function exportLogs(): Promise<string | null> {
  return invoke<string | null>("export_logs");
}

export function deleteAllData(resetSettings: boolean): Promise<void> {
  return invoke("delete_all_data", { resetSettings });
}

/** Asks for confirmation in a native dialog, then quits. */
export function requestQuit(): Promise<void> {
  return invoke("request_quit");
}

/** URL of an app's icon, served by the `appicon` protocol. */
export function iconUrl(appId: string): string {
  return convertFileSrc(appId, "appicon");
}
