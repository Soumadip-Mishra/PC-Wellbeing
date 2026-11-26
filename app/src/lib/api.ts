// Typed wrappers around the Rust commands in src-tauri/src/commands.rs.

import { convertFileSrc, invoke } from "@tauri-apps/api/core";

export type AppKind = "app" | "system" | "unknown";
export type Reason = "audio" | "cpu" | "net";

export interface AppRow {
  appId: string;
  name: string;
  ms: number;
  kind: AppKind;
}

export interface BackgroundRow {
  appId: string;
  name: string;
  ms: number;
  reasons: Reason[];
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

export function trackerStatus(): Promise<TrackerStatus> {
  return invoke<TrackerStatus>("tracker_status");
}

/** URL of an app's icon, served by the `appicon` protocol. */
export function iconUrl(appId: string): string {
  return convertFileSrc(appId, "appicon");
}
