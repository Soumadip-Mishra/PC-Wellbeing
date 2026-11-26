import { describe, expect, it } from "vitest";
import type { AppRow } from "./api";
import { ringArcs, ringSegments } from "./ring";

const row = (appId: string, ms: number, kind: AppRow["kind"] = "app"): AppRow => ({
  appId,
  name: appId,
  ms,
  kind,
});

describe("ringSegments", () => {
  it("gives the top four apps their own color and folds the rest into Other", () => {
    const rows = [
      row("a", 50),
      row("b", 40),
      row("c", 30),
      row("d", 20),
      row("e", 10),
      row("system", 25, "system"),
    ];
    const segments = ringSegments(rows, 175);
    expect(segments.map((s) => s.key)).toEqual(["a", "b", "c", "d", "__other"]);
    expect(segments.map((s) => s.color)).toEqual([
      "var(--series-1)",
      "var(--series-2)",
      "var(--series-3)",
      "var(--series-4)",
      "var(--series-other)",
    ]);
    expect(segments.at(-1)?.ms).toBe(35);
    expect(segments.reduce((sum, s) => sum + s.ms, 0)).toBe(175);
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
