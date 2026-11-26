import { describe, expect, it } from "vitest";
import { addDays, changeText, clockTime, dayLabel, formatDuration, hourLabel, hourRange, minutesLabel, weekdayDate, weekLabel } from "./format";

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
    expect(changeText(82 * MIN, 100 * MIN, "this time yesterday")).toBe("18% less than this time yesterday");
    expect(changeText(112 * MIN, 100 * MIN, "the day before")).toBe("12% more than the day before");
    expect(changeText(100 * MIN, 100 * MIN, "this point last week")).toBe("Same as this point last week");
  });

  it("is empty with nothing to compare", () => {
    expect(changeText(10 * MIN, 0, "the day before")).toBeNull();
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

describe("weeks and hours", () => {
  it("names the current and previous week, else the range", () => {
    expect(weekLabel("2026-11-23", "2026-11-29", "2026-11-26")).toBe("This week");
    expect(weekLabel("2026-11-16", "2026-11-22", "2026-11-26")).toBe("Last week");
    expect(weekLabel("2026-11-09", "2026-11-15", "2026-11-26")).toBe("9-15 Nov");
    expect(weekLabel("2026-11-30", "2026-12-06", "2027-01-20")).toBe("30 Nov - 6 Dec");
  });

  it("labels clock hours", () => {
    expect(hourLabel(0)).toBe("12 AM");
    expect(hourLabel(4)).toBe("4 AM");
    expect(hourLabel(12)).toBe("12 PM");
    expect(hourLabel(23)).toBe("11 PM");
    expect(hourRange(23)).toBe("11 PM - 12 AM");
  });
});

describe("clockTime", () => {
  it("shows the time in the configured zone", () => {
    const ms = Date.UTC(2026, 10, 26, 10, 15);
    expect(clockTime(ms, "Asia/Kolkata")).toBe("3:45 PM");
    expect(clockTime(ms, "UTC")).toBe("10:15 AM");
    expect(clockTime(ms, "Not/AZone")).toBe("10:15 AM");
  });
});

describe("minutesLabel", () => {
  it("formats minutes after midnight on a 12-hour clock", () => {
    expect(minutesLabel(0)).toBe("12:00 AM");
    expect(minutesLabel(240)).toBe("4:00 AM");
    expect(minutesLabel(12 * 60 + 30)).toBe("12:30 PM");
    expect(minutesLabel(23 * 60)).toBe("11:00 PM");
  });
});

describe("weekdayDate", () => {
  it("names the weekday and date", () => {
    expect(weekdayDate("2026-11-30")).toBe("Monday 30 Nov");
  });
});
