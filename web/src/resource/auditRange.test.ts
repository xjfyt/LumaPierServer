import { expect, it } from "vitest";
import { auditRange, invalidAuditRange } from "./auditRange";

it("uses the server date for today and includes both ends of a seven-day period", () => {
  const now = new Date("2026-12-31T17:15:00Z");
  expect(auditRange(1, "Asia/Shanghai", now)).toEqual({ from: "2027-01-01", to: "2027-01-01" });
  expect(auditRange(7, "Asia/Shanghai", now)).toEqual({ from: "2026-12-26", to: "2027-01-01" });
});

it("keeps a 30-day calendar window across a daylight-saving boundary", () => {
  expect(auditRange(30, "America/New_York", new Date("2026-03-09T04:10:00Z")))
    .toEqual({ from: "2026-02-08", to: "2026-03-09" });
});

it("rejects reversed dates but accepts an open or single-day range", () => {
  expect(invalidAuditRange({ from: "2026-06-05", to: "2026-06-01" })).toBe(true);
  expect(invalidAuditRange({ from: "2026-06-05", to: "2026-06-05" })).toBe(false);
  expect(invalidAuditRange({ to: "2026-06-05" })).toBe(false);
});
