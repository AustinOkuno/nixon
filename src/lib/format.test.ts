import { describe, expect, it } from "vitest";
import { dayLabel, formatBytes, formatCompact, formatDuration, formatMinutes, relativeTime } from "./format";

const NOW = Date.UTC(2026, 11, 15, 12, 0, 0);
const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

describe("relativeTime", () => {
  it("handles the last minute and future clocks as 'just now'", () => {
    expect(relativeTime(NOW - 10_000, NOW)).toBe("just now");
    expect(relativeTime(NOW + 5_000, NOW)).toBe("just now");
  });
  it("uses minutes, hours, yesterday and days", () => {
    expect(relativeTime(NOW - 1 * MIN, NOW)).toBe("1 min ago");
    expect(relativeTime(NOW - 42 * MIN, NOW)).toBe("42 min ago");
    expect(relativeTime(NOW - 3 * HOUR, NOW)).toBe("3 h ago");
    expect(relativeTime(NOW - 1 * DAY - HOUR, NOW)).toBe("yesterday");
    expect(relativeTime(NOW - 5 * DAY, NOW)).toBe("5 days ago");
  });
  it("falls back to a date after a week", () => {
    const s = relativeTime(NOW - 30 * DAY, NOW);
    expect(s).toMatch(/Nov/);
    expect(s).toMatch(/15/);
  });
});

describe("formatCompact", () => {
  it("abbreviates large numbers", () => {
    expect(formatCompact(0)).toBe("0");
    expect(formatCompact(999)).toBe("999");
    expect(formatCompact(1_000)).toBe("1k");
    expect(formatCompact(1_250)).toBe("1.3k");
    expect(formatCompact(12_345)).toBe("12.3k");
    expect(formatCompact(250_000)).toBe("250k");
    expect(formatCompact(3_400_000)).toBe("3.4M");
  });
  it("rounds fractions and guards bad input", () => {
    expect(formatCompact(141.6)).toBe("142");
    expect(formatCompact(Number.NaN)).toBe("0");
    expect(formatCompact(-5)).toBe("0");
  });
});

describe("formatMinutes", () => {
  it("formats time saved", () => {
    expect(formatMinutes(0)).toBe("0 min");
    expect(formatMinutes(0.4)).toBe("< 1 min");
    expect(formatMinutes(42.2)).toBe("42 min");
    expect(formatMinutes(60)).toBe("1 h");
    expect(formatMinutes(135)).toBe("2 h 15 min");
    expect(formatMinutes(60 * 30)).toBe("30 h");
  });
});

describe("formatDuration / formatBytes", () => {
  it("formats elapsed timers as m:ss", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(9_400)).toBe("0:09");
    expect(formatDuration(75_000)).toBe("1:15");
  });
  it("formats download sizes", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(147_951_465)).toBe("141 MB");
    expect(formatBytes(1_620_000_000)).toBe("1.5 GB");
  });
});

describe("dayLabel", () => {
  const noon = new Date(2026, 11, 15, 12, 0).getTime();
  it("names today and yesterday by local calendar day", () => {
    expect(dayLabel(new Date(2026, 11, 15, 0, 5).getTime(), noon)).toBe("Today");
    expect(dayLabel(new Date(2026, 11, 14, 23, 59).getTime(), noon)).toBe("Yesterday");
  });
  it("uses a weekday date further back", () => {
    expect(dayLabel(new Date(2026, 11, 10, 9, 0).getTime(), noon)).toBe("Thu, Dec 10");
  });
});
