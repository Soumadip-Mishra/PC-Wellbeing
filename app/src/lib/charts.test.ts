import { describe, expect, it } from "vitest";
import { categoriesIn, durationTicks, hourBars, minutesTick, topKey, weekBars } from "./charts";

const MIN = 60_000;

describe("durationTicks", () => {
  it("uses round steps and covers the maximum", () => {
    expect(durationTicks(50)).toEqual([0, 15, 30, 45, 60]);
    expect(durationTicks(60)).toEqual([0, 15, 30, 45, 60]);
    expect(durationTicks(190)).toEqual([0, 60, 120, 180, 240]);
    expect(durationTicks(0)).toEqual([0, 5]);
    expect(durationTicks(40 * 60)).toEqual([0, 600, 1200, 1800, 2400]);
  });

  it("formats ticks as durations", () => {
    expect([0, 30, 60, 90].map(minutesTick)).toEqual(["0", "30m", "1h", "1h30m"]);
  });
});

describe("topKey", () => {
  it("finds the last positive key", () => {
    expect(topKey({ a: 1, b: 2, c: 0 }, ["a", "b", "c"])).toBe("b");
    expect(topKey({ a: 0 }, ["a", "b"])).toBeNull();
  });
});

describe("hourBars", () => {
  it("labels hours and rounds the top segment", () => {
    const bars = hourBars([
      { hour: 4, foregroundMs: 30 * MIN, backgroundMs: 0 },
      { hour: 13, foregroundMs: 10 * MIN, backgroundMs: 20 * MIN },
      { hour: 0, foregroundMs: 0, backgroundMs: 0 },
    ]);
    expect(bars.map((b) => [b.label, b.foreground, b.background, b.top])).toEqual([
      ["4 AM", 30, 0, "foreground"],
      ["1 PM", 10, 20, "background"],
      ["12 AM", 0, 0, null],
    ]);
  });
});

describe("weekBars", () => {
  const days = [
    {
      date: "2026-11-23",
      totalMs: 90 * MIN,
      categories: [
        { category: "productive" as const, ms: 60 * MIN },
        { category: "browsing" as const, ms: 30 * MIN },
      ],
    },
    { date: "2026-11-24", totalMs: 0, categories: [] },
    { date: "2026-11-27", totalMs: 0, categories: [] },
  ];

  it("stacks categories in order and marks future days", () => {
    const bars = weekBars(days, "2026-11-26");
    expect(bars[0]).toMatchObject({ label: "Mon", productive: 60, browsing: 30, top: "browsing", future: false });
    expect(bars[1]?.top).toBeNull();
    expect(bars[2]?.future).toBe(true);
  });

  it("lists only categories with time, in order", () => {
    expect(categoriesIn(days)).toEqual(["productive", "browsing"]);
  });
});
