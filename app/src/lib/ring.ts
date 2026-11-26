// Geometry and grouping for the screen-time ring.

import type { AppRow } from "./api";
import { strings } from "../strings";

/** Apps with their own color; the rest fold into Other. */
export const RING_APPS = 4;

export interface Segment {
  key: string;
  label: string;
  ms: number;
  /** A CSS color, one of the validated series tokens. */
  color: string;
}

/**
 * The ring's segments: the top apps in fixed color order, then Other for
 * everything else, including System and Unknown app time. Segments sum to
 * `totalMs`.
 */
export function ringSegments(rows: AppRow[], totalMs: number): Segment[] {
  const top = rows.filter((row) => row.kind === "app" && row.ms > 0).slice(0, RING_APPS);
  const segments: Segment[] = top.map((row, i) => ({
    key: row.appId,
    label: row.name,
    ms: row.ms,
    color: `var(--series-${i + 1})`,
  }));
  const rest = totalMs - top.reduce((sum, row) => sum + row.ms, 0);
  if (rest > 0) {
    segments.push({
      key: "__other",
      label: strings.ring.other,
      ms: rest,
      color: "var(--series-other)",
    });
  }
  return segments;
}

export interface Arc {
  /** Visible length along the circle. */
  length: number;
  /** Distance from the top of the ring, clockwise, where the arc starts. */
  start: number;
}

/**
 * Arcs for segments laid end to end around a circle of `circumference`,
 * each followed by a `gap` of surface so neighbors stay apart. A single
 * segment is a full circle with no gap. Arcs shorter than the gap shrink
 * to zero rather than overlap.
 */
export function ringArcs(values: number[], circumference: number, gap: number): Arc[] {
  const total = values.reduce((sum, v) => sum + Math.max(v, 0), 0);
  if (total <= 0) return values.map(() => ({ length: 0, start: 0 }));
  const visible = values.filter((v) => v > 0).length;
  let start = 0;
  return values.map((value) => {
    const share = (Math.max(value, 0) / total) * circumference;
    const length = visible > 1 ? Math.max(share - gap, 0) : share;
    const arc = { length, start };
    start += share;
    return arc;
  });
}
