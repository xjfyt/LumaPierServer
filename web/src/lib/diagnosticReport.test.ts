import { expect, it } from "vitest";
import { diagnosticSnapshot } from "./diagnosticReport";

it("exports only known check results, rebuilding counts without raw details", () => {
  const report = {
    generated_at: "2026-12-12T08:00:00+08:00",
    summary: { ok: 99, note: "private" },
    checks: [
      { key: "database", status: "error", elapsed_ms: 0, label: "private", message: "private database detail" },
      { key: "hbbr_readiness", status: "ok", elapsed_ms: -1, host: "private" },
      { key: "api_runtime", status: "private", elapsed_ms: 1 },
      { key: "private", status: "ok", elapsed_ms: 1 },
    ],
  };
  expect(JSON.parse(JSON.stringify(diagnosticSnapshot(report)))).toEqual({
    generated_at: "2026-12-12T00:00:00.000Z",
    summary: { ok: 1, warning: 0, error: 1 },
    checks: [
      { key: "database", status: "error", elapsed_ms: 0 },
      { key: "hbbr_readiness", status: "ok", elapsed_ms: null },
    ],
    omitted_checks: 2,
  });
});

it("distinguishes full storage from unavailable measurements without exporting paths or extra fields", () => {
  const full = { kind: "signal", status: "low" as const, available_bytes: 0, total_bytes: 1234, path: "/private" };
  const capacity = {
    database_bytes: null, threshold_mib: 1024, config: "private",
    volumes: [full, { ...full, kind: "api", total_bytes: 2 ** 54 }, { ...full, kind: "/private" }],
  };
  const result = diagnosticSnapshot({ generated_at: "private", checks: [], capacity });
  expect(result.generated_at).toBeNull();
  expect(result.capacity).toEqual({
    database_bytes: null, threshold_mib: 1024, omitted_volumes: 1,
    volumes: [
      { kind: "signal", status: "low", available_bytes: 0, total_bytes: 1234 },
      { kind: "api", status: "unknown", available_bytes: null, total_bytes: null },
    ],
  });
});
