import { describe, expect, it } from "vitest";
import type { AppRow } from "./api";
import { ringArcs, ringSegments } from "./ring";

const row = (
  appId: string,
  ms: number,
  kind: AppRow["kind"] = "app",
  category: AppRow["category"] = "other",
): AppRow => ({
  appId,
  name: appId,
  ms,
  kind,
  category,
});

describe("ringSegments", () => {
  it("colors the top four apps by category and folds the rest into Other", () => {
    const rows = [
      row("a", 50, "app", "browsing"),
      row("b", 40, "app", "productive"),
      row("c", 30, "app", "browsing"),
      row("d", 20, "app", "social"),
      row("e", 10),
      row("system", 25, "system"),
    ];
    const segments = ringSegments(rows, 175);
    expect(segments.map((s) => s.key)).toEqual(["a", "b", "c", "d", "__other"]);
    expect(segments.map((s) => s.color)).toEqual([
      "var(--cat-browsing)",
      "var(--cat-productive)",
      "var(--cat-browsing)",
      "var(--cat-social)",
      "var(--series-other)",
    ]);
    expect(segments.at(-1)?.ms).toBe(35);
    expect(segments.reduce((sum, s) => sum + s.ms, 0)).toBe(175);
  });

  it("keeps an app's color when its rank changes", () => {
    const monday = ringSegments([row("a", 50, "app", "browsing"), row("b", 40, "app", "productive")], 90);
    const tuesday = ringSegments([row("b", 50, "app", "productive"), row("a", 40, "app", "browsing")], 90);
    const colorOf = (segments: typeof monday, key: string) => segments.find((s) => s.key === key)?.color;
    expect(colorOf(monday, "a")).toBe(colorOf(tuesday, "a"));
    expect(colorOf(monday, "b")).toBe(colorOf(tuesday, "b"));
  });

  it("never gives System or Unknown app a color of their own", () => {
    const segments = ringSegments([row("system", 60, "system"), row("a", 30), row("unknown", 10, "unknown")], 100);
    expect(segments.map((s) => s.key)).toEqual(["a", "__other"]);
    expect(segments[1]?.ms).toBe(70);
  });

  it("is empty for a day without screen time", () => {
    expect(ringSegments([], 0)).toEqual([]);
  });
});

describe("ringArcs", () => {
  it("lays arcs end to end with a gap after each", () => {
    const arcs = ringArcs([75, 25], 100, 2);
    expect(arcs).toEqual([
      { length: 73, start: 0 },
      { length: 23, start: 75 },
    ]);
  });

  it("draws a single segment as a full circle", () => {
    expect(ringArcs([10], 100, 2)).toEqual([{ length: 100, start: 0 }]);
  });

  it("shrinks tiny arcs to nothing instead of overlapping", () => {
    expect(ringArcs([999, 1], 100, 2)[1]?.length).toBe(0);
  });

  it("handles an empty ring", () => {
    expect(ringArcs([0, 0], 100, 2)).toEqual([
      { length: 0, start: 0 },
      { length: 0, start: 0 },
    ]);
  });
});
