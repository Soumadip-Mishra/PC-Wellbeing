import { describe, expect, it } from "vitest";
import { addDays, changeText, dayLabel, formatDuration } from "./format";

const MIN = 60_000;

describe("formatDuration", () => {
  it("rounds down to whole minutes", () => {
    expect(formatDuration(0)).toBe("0m");
    expect(formatDuration(30_000)).toBe("<1m");
    expect(formatDuration(48 * MIN + 59_000)).toBe("48m");
    expect(formatDuration(120 * MIN)).toBe("2h");
    expect(formatDuration(252 * MIN)).toBe("4h 12m");
  });
});

describe("changeText", () => {
  it("compares against the right reference", () => {
    expect(changeText(82 * MIN, 100 * MIN, true)).toBe("18% less than this time yesterday");
    expect(changeText(112 * MIN, 100 * MIN, false)).toBe("12% more than the day before");
    expect(changeText(100 * MIN, 100 * MIN, true)).toBe("Same as this time yesterday");
  });

  it("is empty with nothing to compare", () => {
    expect(changeText(10 * MIN, 0, true)).toBeNull();
  });
});

describe("dates", () => {
  it("moves across month and year ends", () => {
    expect(addDays("2026-11-30", 1)).toBe("2026-12-01");
    expect(addDays("2027-01-01", -1)).toBe("2026-12-31");
    expect(addDays("2028-03-01", -1)).toBe("2028-02-29");
  });

  it("labels days relative to today", () => {
    expect(dayLabel("2026-11-26", "2026-11-26")).toBe("Today");
    expect(dayLabel("2026-11-25", "2026-11-26")).toBe("Yesterday");
    expect(dayLabel("2026-11-24", "2026-11-26")).toBe("Tue 24 Nov");
  });
});
