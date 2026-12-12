export function changePageSelection<T extends { id: number }>(
  selected: T[], rows: T[], checked: boolean, limit: number,
): T[] {
  const next = new Map(selected.map((row) => [row.id, row]));
  for (const row of rows) {
    if (!Number.isSafeInteger(row.id) || row.id <= 0) return selected;
    if (!checked) next.delete(row.id);
    else if (!next.has(row.id)) next.set(row.id, row);
  }
  return next.size > limit ? selected : [...next.values()];
}
