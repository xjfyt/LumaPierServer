import { expect, it } from "vitest";
import { activityCsv, activityLine, activityScale, activitySummary, validActivityDays } from "./activitySeries";

const series = [
  { day: "2028-02-28", sessions: 8, controllers: 2, devices: 4, logins: 2 },
  { day: "2028-02-29", sessions: 0, controllers: 0, devices: 0, logins: 1 },
  { day: "2028-03-01", sessions: 8, controllers: 3, devices: 5, logins: 1 },
];

it("sums sessions only, includes zero days in averages and links to the most recent peak", () => {
  expect(activitySummary(series, "sessions")).toEqual({ total: 16, average: 16 / 3, peak: series[2] });
  for (const key of ["controllers", "devices", "logins"] as const) {
    expect(activitySummary(series, key).total).toBeUndefined();
  }
  expect(activitySummary(series, "logins").peak).toBe(series[0]);
  expect(activitySummary([series[1]], "sessions")).toEqual({ total: 0, average: 0, peak: undefined });
});

it("rejects missing, repeated, reversed and invalid dates without losing a real leap day", () => {
  expect(validActivityDays(series)).toBe(true);
  for (const invalid of [
    [series[0], series[2]], [series[0], series[0]], [series[2], series[1]],
    [{ ...series[1], day: "2027-02-29" }], [{ ...series[1], logins: NaN }],
  ]) {
    expect(validActivityDays(invalid)).toBe(false);
    expect(activityCsv(invalid, ["day"])).toBeNull();
  }
});

it("scales daily data from zero to a readable grid and keeps curves within each interval", () => {
  for (const values of [[0], [0, 0, 0], [15, 7, 0, 0, 22, 1, 17], [1, 7500, 20000, 20001]]) {
    const scale = activityScale(Math.max(...values));
    expect(scale).toBeGreaterThanOrEqual(Math.max(1, ...values));
    expect(scale % 4).toBe(0);
    const [start, ...segments] = activityLine(values, scale).split("C");
    expect(start).toContain("M");
    expect(segments).toHaveLength(values.length - 1);
    let previous = Number(start.split(",")[1]);
    segments.forEach((segment, i) => {
      const [, first, , last, , y] = segment.split(/[ ,]/).map(Number);
      expect(y).toBeCloseTo(100 - 100 * values[i + 1] / scale);
      for (const control of [first, last]) {
        expect(control).toBeGreaterThanOrEqual(Math.min(previous, y));
        expect(control).toBeLessThanOrEqual(Math.max(previous, y));
      }
      previous = y;
    });
  }
});

it("exports exactly the four daily counts, preserving zero and omitting identifiers", () => {
  const day = { day: "2026-12-19", sessions: 0, controllers: 3, devices: 4, logins: 2, id: "omitted" };
  const headings = ["日期", "a,b", 'c"d', "被控", "登录"];
  expect(activityCsv([day], headings)).toBe('\uFEFF"日期","a,b","c""d","被控","登录"\r\n2026-12-19,0,3,4,2\r\n');
  expect(activityCsv([{ ...day, day: "bad date" }], headings)).toBeNull();
  expect(activityCsv([{ ...day, sessions: -1 }], headings)).toBeNull();
  expect(activityCsv([], headings)).toBeNull();
});
