import type { Capacity } from "../pages/StorageCapacity";

const checkKeys = new Set([
  "database", "api_runtime", "webclient_config", "id_command_port", "relay_command_port",
  "hbbs_readiness", "hbbr_readiness", "storage_capacity",
]);
const volumeKinds = new Set(["api", "signal", "configuration", "recordings", "uploads", "runtime"]);

function measurement(value: number | null) {
  return value !== null && Number.isSafeInteger(value) && value >= 0 ? value : null;
}

function storageSummary(capacity: Capacity) {
  const volumes = capacity.volumes.filter(({ kind }) => volumeKinds.has(kind)).map((volume) => {
    const available = measurement(volume.available_bytes);
    const total = measurement(volume.total_bytes);
    const measured = available !== null && total !== null && total > 0 && available <= total
      && (volume.status === "ok" || volume.status === "low");
    return {
      kind: volume.kind,
      status: measured ? volume.status : "unknown",
      available_bytes: measured ? available : null,
      total_bytes: measured ? total : null,
    };
  });
  return {
    database_bytes: measurement(capacity.database_bytes),
    threshold_mib: measurement(capacity.threshold_mib),
    volumes,
    omitted_volumes: capacity.volumes.length - volumes.length,
  };
}

// Construct the download field by field. Diagnostic labels and messages can include host details.
export function diagnosticSnapshot(report: {
  generated_at: string;
  checks: { key: string; status: string; elapsed_ms: number }[];
  capacity?: Capacity;
}) {
  const summary = { ok: 0, warning: 0, error: 0 };
  const checks = report.checks.flatMap(({ key, status, elapsed_ms }) => {
    if (!checkKeys.has(key) || (status !== "ok" && status !== "warning" && status !== "error")) return [];
    summary[status]++;
    return [{ key, status, elapsed_ms: measurement(elapsed_ms) }];
  });
  const timestamp = typeof report.generated_at === "string" && /T.*(?:Z|[+-]\d{2}:\d{2})$/.test(report.generated_at)
    ? Date.parse(report.generated_at) : NaN;
  return {
    generated_at: Number.isFinite(timestamp) ? new Date(timestamp).toISOString() : null,
    summary,
    checks,
    omitted_checks: report.checks.length - checks.length,
    capacity: report.capacity ? storageSummary(report.capacity) : undefined,
  };
}
