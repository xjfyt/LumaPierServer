import { expect, it } from "vitest";
import { auditPageIds, isSelectedCsv } from "./auditExport";

it("exports the displayed record IDs and uses row_id for alarms instead of a device ID", () => {
  expect(auditPageIds([{ id: 7 }, { id: 3 }], "id")).toBe("7,3");
  expect(auditPageIds([{ id: "123", row_id: 18 }], "row_id")).toBe("18");
  const page = Array.from({ length: 100 }, (_, index) => ({ id: index + 1 }));
  expect(auditPageIds(page, "id")?.split(",")).toHaveLength(100);
  expect(auditPageIds([...page, { id: 101 }], "id")).toBeNull();
});

it("blocks a partial or ambiguous audit page instead of exporting a broader selection", () => {
  expect(auditPageIds([], "id")).toBeNull();
  for (const id of [0, -1, 1, 2.5, "2", undefined, Number.MAX_SAFE_INTEGER + 1]) {
    expect(auditPageIds([{ id: 1 }, { id }], "id")).toBeNull();
  }
  expect(isSelectedCsv("text/csv; charset=utf-8", "selected")).toBe(true);
  expect(isSelectedCsv("text/csv", undefined)).toBe(false);
  expect(isSelectedCsv("text/html", "selected")).toBe(false);
});
