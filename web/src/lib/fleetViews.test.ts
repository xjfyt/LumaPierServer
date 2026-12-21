import { afterEach, expect, it, vi } from "vitest";
import type { FilterDef } from "../resource/types";
import {
  FLEET_NAME_LIMIT, FLEET_VIEW_LIMIT, fleetStorageKey, initialDeviceMode, inspections, inventoryLayout,
  parseFleetViews, recentDevicesFirst, toggleRecentDevices, validFleetFilters,
} from "./fleetViews";

const fields: FilterDef[] = [
  { name: "id", label: "id" },
  { name: "group_id", label: "group", type: "device_group" },
  { name: "online", label: "online", type: "select", options: [{ value: "false", label: "offline" }] },
  { name: "inspection", label: "check", type: "select", options: inspections },
];

it("limits local device views to one account and role", () => {
  expect(fleetStorageKey("A", "admin")).toBeTruthy();
  expect(fleetStorageKey("A", "admin")).not.toBe(fleetStorageKey("A", "devices"));
  expect(fleetStorageKey("A", "admin")).not.toBe(fleetStorageKey("a", "admin"));
  expect(fleetStorageKey(undefined, "admin")).toBeNull();
  expect(fleetStorageKey("A", "member")).toBeNull();
});

it("opens watch links only where stars are available and keeps the member wall default", () => {
  expect(initialDeviceMode("peers", "watch", true)).toBe("watch");
  expect(initialDeviceMode("peers", "watch", false)).toBe("table");
  expect(initialDeviceMode("peers", "wall", true)).toBe("wall");
  expect(initialDeviceMode("my_peer", null, false)).toBe("wall");
  expect(initialDeviceMode("my_peer", "table", false)).toBe("table");
  expect(initialDeviceMode("accessible_peer", null, false)).toBe("wall");
  for (const resource of ["my_peer", "users", "accessible_peer"]) {
    expect(initialDeviceMode(resource, "watch", true)).toBe("table");
  }
});

it("sorts the whole result by most recent heartbeat without widening current filters", () => {
  const filters = { alias: "Lab", online: "true", group_id: "4", inspection: "ungrouped" };
  const sorted = toggleRecentDevices({ ...filters, order_by: "id" });
  expect(recentDevicesFirst(sorted)).toBe(true);
  expect(sorted).toEqual({ ...filters, order_by: "last_online_time", order: "desc" });
  expect(toggleRecentDevices(sorted)).toEqual(filters);
  expect(recentDevicesFirst(sorted)).toBe(true);
});

it("restores exact matches and inspection intersections, never watch membership or credentials", () => {
  const filters = { id: "001", exact_id: "true", online: "false", group_id: "0", inspection: "stale" };
  const view = { name: "Support", mode: "watch", filters };
  const stored = JSON.stringify([{ ...view, name: " Support ", row_ids: "1", token: "extra" }, view]);
  expect(parseFleetViews(stored, fields)).toEqual([view]);
  expect(parseFleetViews(stored, fields.filter((field) => field.name !== "group_id"))).toEqual([]);
  expect(parseFleetViews(stored, fields.map((field) => field.name === "group_id"
    ? { ...field, type: "select", options: [{ label: "Current", value: 7 }] } : field))).toEqual([]);
  expect(validFleetFilters({}, fields)).toBe(true);
  for (const extra of [{ id: "" }, { group_id: "-1" }, { group_id: "2147483648" }, { inspection: "old" },
    { online: true }, { exact_id: "false" }, { id: "x".repeat(129) }, { row_ids: "3" }, { token: "x" }]) {
    expect(validFleetFilters({ ...filters, ...extra }, [...fields, { name: "token", label: "token" }])).toBe(false);
  }
  expect(validFleetFilters({ exact_id: "true" }, fields)).toBe(false);
});

it("only restores owners if the scope exposes the field and the identifier is valid", () => {
  const admin = [...fields, { name: "owner_id", label: "userId" }];
  for (const owner_id of ["0", "123", "2147483647"]) {
    expect(validFleetFilters({ owner_id }, admin)).toBe(true);
    expect(validFleetFilters({ owner_id }, fields)).toBe(false);
  }
  for (const owner_id of ["-1", "1.5", "2e3", "00", "2147483648", "NaN"]) {
    expect(validFleetFilters({ owner_id }, admin)).toBe(false);
  }
});

it("ignores corrupt and duplicate entries and bounds stored names and total views", () => {
  for (const raw of ["{", "true", "null", "[null,3,{}]", null]) expect(parseFleetViews(raw, fields)).toEqual([]);
  const valid = { mode: "table", name: "one", filters: {} };
  const invalid = [{ mode: "abc" }, { name: " " }, { name: "a".repeat(FLEET_NAME_LIMIT + 1) }, { filters: [] }];
  const extras = Array.from({ length: FLEET_VIEW_LIMIT }, (_, i) => ({ ...valid, name: String(i) }));
  const items = [...invalid.map((changes) => ({ ...valid, ...changes })), valid, valid, ...extras];
  expect(parseFleetViews(JSON.stringify(items), fields)).toEqual([valid, ...extras.slice(0, -1)]);
});


afterEach(() => vi.unstubAllGlobals());

it("keeps cards strictly within the management scope and honors explicit navigation", () => {
  expect(initialDeviceMode("peers", null, true, "cards")).toBe("cards");
  expect(initialDeviceMode("peers", "table", true, "cards")).toBe("table");
  expect(initialDeviceMode("peers", "cards", true, "table")).toBe("cards");
  expect(initialDeviceMode("peers", "wall", true, "cards")).toBe("wall");
  expect(initialDeviceMode("peers", "watch", true, "cards")).toBe("watch");
  for (const resource of ["peers", "my_peer", "accessible_peer", "users"]) {
    expect(initialDeviceMode(resource, "cards", true)).toBe("table");
  }
  const entry = { name: "Ops", filters: { id: "123" }, mode: "cards" };
  expect(parseFleetViews(JSON.stringify([entry]), fields)).toEqual([]);
  expect(parseFleetViews(JSON.stringify([entry]), fields, true)).toEqual([entry]);
});

it("remembers only inventory layouts, independently per administrator", () => {
  const map = new Map<string, string>();
  vi.stubGlobal("localStorage", { getItem: map.get.bind(map), setItem: map.set.bind(map) });
  const prefs = inventoryLayout("Admin");
  expect(prefs.read()).toBe("cards");
  prefs.remember("table");
  prefs.remember("watch");
  prefs.remember("wall");
  inventoryLayout().remember("table");
  expect([...map.values()]).toEqual(["table"]);
  expect(inventoryLayout("Admin").read()).toBe("table");
  expect(inventoryLayout("admin").read()).toBe("cards");
  prefs.remember("cards");
  expect(prefs.read()).toBe("cards");
  map.forEach((_, key) => map.set(key, "watch"));
  expect(prefs.read()).toBe("cards");
});

it("retains a usable default when browser storage is blocked", () => {
  const blocked = () => { throw new Error("denied"); };
  vi.stubGlobal("localStorage", { getItem: blocked, setItem: blocked });
  const prefs = inventoryLayout("Ops");
  prefs.remember("table");
  expect(prefs.read()).toBe("cards");
});
