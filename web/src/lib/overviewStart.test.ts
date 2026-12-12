import { expect, it } from "vitest";
import { overviewStart } from "./overviewStart";

it("shows the same startup instant in each display zone without reinterpreting the server clock as UTC", () => {
  const row = { start_time: "2026-12-12 08:00:00", generated_at: "2026-12-12T00:01:30.928011+00:00", uptime_seconds: 90 };
  expect(overviewStart(row, "Asia/Shanghai")).toBe("2026-12-12 08:00:00");
  expect(overviewStart(row, "UTC")).toBe("2026-12-12 00:00:00");
  expect(overviewStart({ ...row, generated_at: "" }, "UTC")).toBe("—");
  expect(overviewStart({ ...row, start_time: "2026-12-12T01:00:00+01:00", uptime_seconds: 0 }, "UTC"))
    .toBe("2026-12-12 00:00:00");
});
