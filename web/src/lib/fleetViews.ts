import type { FilterDef } from "../resource/types";

export const inspections = [
  { value: "offline", label: "fleetInspectionOffline" },
  { value: "unreported", label: "fleetInspectionUnreported" },
  { value: "stale", label: "fleetInspectionStale" },
  { value: "disabled", label: "fleetInspectionDisabled" },
  { value: "ungrouped", label: "fleetInspectionUngrouped" },
];

export const FLEET_VIEW_LIMIT = 12;
export const FLEET_NAME_LIMIT = 32;
export type FleetMode = "cards" | "table" | "wall" | "watch";
export interface FleetView {
  name: string;
  mode: FleetMode;
  filters: Record<string, string>;
}

export function fleetStorageKey(account: string | undefined, role: string) {
  return account && (role === "admin" || role === "devices")
    ? `lumapier:fleet-views:v1:${role}:${account}` : null;
}

// Only the management layout is sticky. A watch wall link or a saved search
// must not silently narrow the device directory the next time it is opened.
export function inventoryLayout(account?: string) {
  const key = account && `lumapier:peer-layout:v1:admin:${account}`;
  return {
    read(): "cards" | "table" {
      try {
        if (key && localStorage.getItem(key) === "table") return "table";
      } catch { /* Storage can be disabled by the browser. */ }
      return "cards";
    },
    remember(mode: FleetMode) {
      if (!key || (mode !== "cards" && mode !== "table")) return;
      try { localStorage.setItem(key, mode); } catch { /* Keep the in-memory choice. */ }
    },
  };
}

export function initialDeviceMode(resource: string, view: string | null, canWatch: boolean,
  layout?: "cards" | "table"): FleetMode {
  if (resource === "peers" && layout && (view === null || view === "cards")) return view ?? layout;
  if (resource === "peers" && canWatch && view === "watch") return "watch";
  if ((resource === "accessible_peer" || resource === "my_peer") && view === null) return "wall";
  return view === "wall" && ["peers", "my_peer", "accessible_peer"].includes(resource) ? "wall" : "table";
}

export function recentDevicesFirst(filters: Record<string, string>): boolean {
  return filters.order_by === "last_online_time" && filters.order === "desc";
}

export function toggleRecentDevices(filters: Record<string, string>) {
  const next = { ...filters };
  if (recentDevicesFirst(filters)) {
    delete next.order_by;
    delete next.order;
  } else {
    next.order_by = "last_online_time";
    next.order = "desc";
  }
  return next;
}

// Only store explicit peer search inputs. Never serialize the list request,
// selected IDs, returned rows or any future filters without reviewing them.
const supported = new Set([
  "id", "hostname", "alias", "online", "inspection", "group_id", "owner_id",
  "username", "ip", "os", "version", "order_by", "order",
]);

export function validOwnerId(value: string) {
  return /^(0|[1-9]\d{0,9})$/.test(value) && Number(value) <= 2147483647;
}

export function validFleetFilters(value: unknown, fields: FilterDef[]): value is FleetView["filters"] {
  if (!value || typeof value !== "object" || Array.isArray(value)) return false;
  return Object.entries(value).every(([key, text]) => {
    if (key === "exact_id") return text === "true" && Object.hasOwn(value, "id");
    if (!supported.has(key) || typeof text !== "string" || !text.trim() || text.length > 128) return false;
    const field = fields.find((item) => item.name === key);
    if (!field) return false;
    if (key === "owner_id" && !validOwnerId(text)) return false;
    if (key === "group_id" && (!/^\d{1,10}$/.test(text) || Number(text) > 2147483647)) return false;
    if (field.type === "select") return field.options?.some((item) => String(item.value) === text) ?? false;
    return !field.type || field.type === "text" || field.type === "device_group";
  });
}

export function parseFleetViews(raw: string | null, fields: FilterDef[], managed = false): FleetView[] {
  if (!raw) return [];
  const views: FleetView[] = [];
  try {
    const items: unknown = JSON.parse(raw);
    if (!Array.isArray(items)) return [];
    for (const item of items) {
      if (views.length === FLEET_VIEW_LIMIT) break;
      if (!item || typeof item !== "object") continue;
      const { name, mode, filters } = item;
      // An obsolete or restricted field must invalidate the whole view.
      // Keeping the remaining fields could silently broaden the result.
      if (typeof name !== "string" || !name.trim() || name.length > FLEET_NAME_LIMIT ||
          views.some((view) => view.name === name.trim()) ||
          !(mode === "cards" && managed || ["table", "wall", "watch"].includes(mode)) || !validFleetFilters(filters, fields)) continue;
      views.push({ name: name.trim(), mode, filters });
    }
  } catch {
    return [];
  }
  return views;
}
