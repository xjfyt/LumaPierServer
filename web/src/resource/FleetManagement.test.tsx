import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { FleetManagement, fleetPreset, inventoryColumns, inventoryFilters, matchesOwner, sortInventory } from "./FleetManagement";
import { fleetLabels } from "./fleetLabels";

const t = (key: string) => key;
vi.mock("react-i18next", () => ({ useTranslation: () => ({ t, i18n: { language: "zh-CN" } }) }));
vi.mock("../lib/api", () => ({ apiGet: vi.fn() }));
vi.mock("../lib/auth", () => ({ getAuthSessionId: () => "test" }));
vi.mock("@tanstack/react-query", () => ({
  useQuery: () => ({ data: { totals: { devices: 144, online_devices: 79, unassigned_devices: 0 } } }),
}));
vi.mock("../components/PeerInfoDrawer", () => ({ PeerInfoDrawer: () => <button>details</button> }));
vi.mock("../components/PeerQuickActions", () => ({
  PeerQuickActions: ({ scope, compact }: { scope: string; compact: boolean }) => <button>{scope} {compact && "compact"}</button>,
}));

it("does not trust a server that ignores the owner filter or returns a mixed page", () => {
  const row = { owner_id: 0, user_id: 0 };
  expect(matchesOwner("0", { list: [row] })).toBe(false);
  expect(matchesOwner("0", { owner_id: 0, list: [row] })).toBe(true);
  expect(matchesOwner("28", { owner_id: 28, list: [] })).toBe(true);
  expect(matchesOwner("0", { owner_id: 0, list: [row, { ...row, user_id: 1 }] })).toBe(false);
  expect(matchesOwner("0", { owner_id: 0, list: [row, { ...row, owner_id: 1 }] })).toBe(false);
  expect(matchesOwner("-1", { owner_id: -1, list: [] })).toBe(false);
});

it("puts owner and device group on the primary row without changing operator fields", () => {
  const fields = [{ name: "group_id", label: "groupId", advanced: true }, { name: "alias", label: "alias" }];
  const admin = inventoryFilters(fields);
  expect(admin.filter((field) => !field.advanced).map((field) => field.name)).toEqual(["group_id", "owner_id"]);
  expect(fields[0].advanced).toBe(true);
  expect(fields).toHaveLength(2);
});

it("presets clear exact matches and competing filters but preserve sort direction", () => {
  const sort = { order: "desc", order_by: "hostname" };
  const draft = { ...sort, id: "123", exact_id: "true", inspection: "offline", owner_id: "0" };
  expect(fleetPreset(draft, { online: "true" })).toEqual({ ...sort, online: "true" });
  expect(fleetPreset(draft, {})).toEqual(sort);
  const html = renderToStaticMarkup(<FleetManagement filters={{ ...sort, owner_id: "0" }} apply={vi.fn()} />);
  expect(html.match(/aria-pressed="true"/g)).toHaveLength(1);
  expect(html.replace(/<[^>]+>/g, "")).toContain("全部设备144online79offline—noHeartbeat—未绑定账号0");
  expect(html).toMatch(/<option value="unassigned_devices" selected="">未绑定账号 · 0<\/option>/);
  const combined = renderToStaticMarkup(<FleetManagement filters={draft} apply={vi.fn()} />);
  expect(combined).not.toContain('aria-pressed="true"');
  expect(combined).toContain('<option value="" disabled="" selected="">filters</option>');
});

it("sorts recent heartbeats first and IDs ascending without losing filters", () => {
  const filters = { owner_id: "0", group_id: "42" };
  const recent = sortInventory(filters, "last_online_time");
  expect(recent).toEqual({ ...filters, order_by: "last_online_time", order: "desc" });
  expect(sortInventory(recent, "last_online_time")).toEqual({ ...filters, order_by: "last_online_time" });
  const ids = sortInventory(recent, "id");
  expect(ids).toEqual({ ...filters, order_by: "id" });
  expect(sortInventory(ids, "id")).toEqual({ ...ids, order: "desc" });
});

it.each(["en", "ru", "zh-CN"])("distinguishes the account from the OS user and exposes filters in %s", (language) => {
  const columns = inventoryColumns(language, t, "UTC", vi.fn());
  const labels = fleetLabels(language);
  const row = { username: "local", owner_name: "cloud", owner_id: 9, group_name: "east", group_id: 2,
    status: 2, last_online_time: 920, as_of: 1000 };
  const render = (item: Record<string, unknown>) => renderToStaticMarkup(
    <div>{columns.map((column) => <div key={column.key}>{column.render?.(item, t)}</div>)}</div>,
  );
  const html = render(row);
  expect(html).toContain(`aria-label="${labels.narrow} · ${labels.owner} · cloud"`);
  expect(html).toContain(`aria-label="${labels.narrow} · targetDeviceGroup · east"`);
  expect(html).not.toContain("local");
  expect(html).toContain("online");
  expect(html).toContain("disabled");
  expect(html).toContain("admin compact");
  expect(render({ user_id: 6 })).toContain("#6");
  expect(render({ user_id: 0 })).toContain(labels.unassigned);
});
