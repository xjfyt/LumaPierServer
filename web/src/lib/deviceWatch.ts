export const WATCH_LIMIT = 100;

export function deviceWatchKey(account?: string) {
  return account ? `lumapier:device-watch:v1:${account}` : null;
}

export function isDeviceRowId(id: unknown): id is number {
  return typeof id === "number" && Number.isInteger(id) && id > 0 && id <= 2147483647;
}

export function parseDeviceWatch(value: string | null): number[] {
  if (!value) return [];
  try {
    const parsed: unknown = JSON.parse(value);
    return Array.isArray(parsed)
      ? Array.from(new Set(parsed.filter(isDeviceRowId))).slice(0, WATCH_LIMIT)
      : [];
  } catch {
    return [];
  }
}

// An empty watch must never become an unfiltered peer request.
export function deviceWatchParams(ids: number[]) {
  return ids.length ? { row_ids: ids.join(","), page: 1, page_size: WATCH_LIMIT } : null;
}
