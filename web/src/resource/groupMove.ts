export type GroupKind = "users" | "peers";
export interface GroupMember {
  id: number;
  label: string;
  group_id: number;
  group_name: string;
}

export function groupMember(kind: GroupKind, row: Record<string, unknown>): GroupMember | null {
  const id = kind === "users" ? row.id : row.row_id;
  const group = row.group_id;
  if (typeof id !== "number" || !Number.isSafeInteger(id) || id < 1 ||
      typeof group !== "number" || !Number.isSafeInteger(group) || group < 0) return null;
  if (kind === "users" && (row.is_admin || row.can_batch_group !== true)) return null;
  const label = kind === "users"
    ? String(row.username ?? "")
    : [row.alias || row.hostname, row.id].filter(Boolean).join(" · ");
  return { id, label, group_id: group, group_name: String(row.group_name || "") };
}

export const batchLimit = 100;

export function groupMovePayload(selected: GroupMember[], destination: string) {
  if (!/^(0|[1-9][0-9]*)$/.test(destination) || !Number.isSafeInteger(Number(destination)) ||
      !selected.length || selected.length > batchLimit) return null;
  const group_id = Number(destination);
  if (selected.every((row) => row.group_id === group_id)) return null;
  return { group_id, members: selected.map(({ id, group_id }) => ({ id, group_id })) };
}
