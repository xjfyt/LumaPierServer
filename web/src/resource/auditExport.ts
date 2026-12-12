export function auditPageIds(rows: Record<string, unknown>[], idField: string): string | null {
  if (!rows.length || rows.length > 100) return null;
  const ids = rows.map((row) => row[idField]);
  if (ids.some((id) => typeof id !== "number" || !Number.isSafeInteger(id) || id <= 0)) return null;
  return new Set(ids).size === ids.length ? ids.join(",") : null;
}

export function isSelectedCsv(contentType: unknown, scope: unknown) {
  return String(contentType).split(";")[0].trim().toLowerCase() === "text/csv" && scope === "selected";
}
