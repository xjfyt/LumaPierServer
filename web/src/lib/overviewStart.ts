import { formatDateTime } from "./dateFormat";

export function overviewStart(
  { start_time, generated_at, uptime_seconds }: { start_time: string; generated_at: string; uptime_seconds: number },
  timeZone?: string,
) {
  // Legacy start_time is server-local wall time. The snapshot timestamp has an explicit offset.
  const absolute = /T.*(?:Z|[+-]\d{2}:\d{2})$/;
  if (absolute.test(start_time) && Number.isFinite(Date.parse(start_time))) {
    return formatDateTime(start_time, timeZone);
  }
  if (!absolute.test(generated_at) || !Number.isSafeInteger(uptime_seconds) || uptime_seconds < 0) return "—";
  const started = new Date(Date.parse(generated_at) - uptime_seconds * 1000);
  return Number.isFinite(started.getTime()) ? formatDateTime(started, timeZone) : "—";
}
