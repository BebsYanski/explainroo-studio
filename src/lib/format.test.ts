import { describe, expect, it } from "vitest";
import { baseName, formatBytes, formatClock, formatDuration, parseDbTime, relativeTime } from "./format";

describe("format", () => {
  it("reads SQLite UTC timestamps", () => {
    expect(parseDbTime("2026-11-25 10:00:00")?.toISOString()).toBe("2026-11-25T10:00:00.000Z");
    expect(parseDbTime("2026-11-25 10:00:00.250")?.toISOString()).toBe("2026-11-25T10:00:00.250Z");
    expect(parseDbTime("garbage")).toBeNull();
    expect(parseDbTime(null)).toBeNull();
  });

  it("describes relative times without guessing", () => {
    const now = new Date("2026-12-03T12:00:00Z");
    expect(relativeTime("2026-12-03 11:59:50", now)).toBe("just now");
    expect(relativeTime("2026-12-03 09:00:00", now)).toMatch(/3 hours ago/);
    expect(relativeTime("2026-11-30 12:00:00", now)).toMatch(/3 days ago/);
    expect(relativeTime(null, now)).toBe("unknown");
  });

  it("takes the last path component on any platform", () => {
    expect(baseName("/home/a/videos/demo")).toBe("demo");
    expect(baseName("C:\\videos\\demo\\")).toBe("demo");
  });

  it("formats durations", () => {
    expect(formatDuration(850)).toBe("850 ms");
    expect(formatDuration(3200)).toBe("3.2 s");
    expect(formatDuration(125_000)).toBe("2 min 5 s");
    expect(formatDuration(3_780_000)).toBe("1 h 3 min");
    expect(formatDuration(null)).toBe("–");
  });
});

describe("formatBytes and formatClock", () => {
  it("formats sizes", () => {
    expect([formatBytes(10), formatBytes(5 * 1024), formatBytes(3.45 * 1024 * 1024), formatBytes(2 * 1024 ** 3), formatBytes(null)]).toEqual(["1 KB", "5 KB", "3.5 MB", "2.0 GB", ""]);
  });
  it("formats media length", () => {
    expect([formatClock(7.4), formatClock(125), formatClock(3723), formatClock(null), formatClock(-1)]).toEqual(["0:07", "2:05", "1:02:03", "", ""]);
  });
});
