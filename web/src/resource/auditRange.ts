import { formatDateTime } from "../lib/dateFormat";

export function auditRange(days: 1 | 7 | 30, timeZone: string, now = new Date()) {
  const to = formatDateTime(now, timeZone).slice(0, 10);
  // Shift calendar dates instead of hours so the range includes today across DST transitions.
  const start = new Date(`${to}T00:00:00Z`);
  start.setUTCDate(start.getUTCDate() - days + 1);
  return { from: start.toISOString().slice(0, 10), to };
}

export function invalidAuditRange(params: Record<string, string>) {
  return Boolean(params.from && params.to && params.from > params.to);
}
