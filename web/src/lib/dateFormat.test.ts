import { expect, it } from "vitest";
import { formatDateTime } from "./dateFormat";

it("keeps recent events, audit rows and explicit offsets on the same audit day", () => {
  for (const value of [
    "2026-12-19T16:03:04.123456",
    "2026-12-19T16:03:04",
    "2026-12-19 16:03:04",
    "2026-12-19T16:03:04Z",
    "2026-12-20T00:03:04+08:00",
    "2026-12-19T11:03:04-05:00",
  ]) {
    expect(formatDateTime(value, "Asia/Shanghai")).toBe("2026-12-20 00:03:04");
    expect(formatDateTime(value, "UTC")).toBe("2026-12-19 16:03:04");
  }
  expect(formatDateTime("missing", "UTC")).toBe("missing");
  expect(formatDateTime(null, "UTC")).toBe("");
});
