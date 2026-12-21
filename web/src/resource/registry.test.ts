import { expect, it, vi } from "vitest";
import { ADMIN_RESOURCES, MY_RESOURCES, resourcePath } from "./registry";

vi.mock("../lib/api", () => ({ apiGet: vi.fn(), apiPost: vi.fn(), apiPut: vi.fn(), http: {} }));

it("preselects the default user group while allowing explicit removal of group membership", () => {
  const users = ADMIN_RESOURCES.find((resource) => resource.name === "users");
  expect(users?.fields.find(({ name }) => name === "group_id")).toMatchObject({
    defaultValue: 1,
    relation: { includeEmptyOption: true, emptyLabel: "groupUnassigned" },
  });
});

it("lists both account states but offers only enabled users as deployment defaults", () => {
  const users = ADMIN_RESOURCES.find((resource) => resource.name === "users");
  expect(users?.filters?.find(({ name }) => name === "status")?.options?.map(({ value }) => value))
    .toEqual([1, 2]);
  const tokens = ADMIN_RESOURCES.find((resource) => resource.name === "deployment_tokens");
  const defaults = tokens?.fields.filter(({ name }) => name.startsWith("default_"));
  expect(defaults?.map(({ defaultValue }) => defaultValue)).toEqual([0, 0, 0]);
  expect(defaults?.find(({ name }) => name === "default_user_id")?.relation?.params).toEqual({ status: 1 });
  const peers = ADMIN_RESOURCES.find((resource) => resource.name === "peers");
  expect(peers?.fields.find(({ name }) => name === "user_id")?.relation?.params).toBeUndefined();
});

it("exposes only the read-only authorized device fields to the accessible-device view", () => {
  const list = MY_RESOURCES.find((resource) => resource.name === "accessible_peer");
  expect(list).toBeDefined();
  if (!list) return;
  expect(resourcePath(list)).toBe("/my/accessible");
  expect(list.api).toBe("/api/admin/my/peer/accessible");
  expect([list.canCreate, list.canEdit, list.canDelete]).toEqual([false, false, false]);
  expect(list.rowActions).toBeUndefined();
  expect(list.columns.map(({ key }) => key)).toEqual(["id", "presence", "__accessible_peer_actions", "alias", "os", "group_id", "last_online_time"]);
  expect(list.filters?.map(({ name }) => name)).toEqual([
    "id", "hostname", "alias", "online", "group_id", "os", "version", "order_by", "order",
  ]);
  expect(list.filters?.find(({ name }) => name === "order_by")?.options?.map(({ value }) => value))
    .toEqual(["id", "hostname", "last_online_time"]);
});

it("keeps the separate ownership and management views and their existing actions", () => {
  const owned = MY_RESOURCES.find((resource) => resource.name === "my_peer");
  const managed = ADMIN_RESOURCES.find((resource) => resource.name === "peers");
  expect(owned?.api).toBe("/api/admin/my/peer");
  expect(owned?.columns.some(({ key }) => key === "__my_peer_actions")).toBe(true);
  expect(managed?.api).toBe("/api/admin/peer");
  expect(managed?.columns.some(({ key }) => key === "__peer_actions")).toBe(true);
});

it("keeps deployment history read-only and limits it to the public event fields", () => {
  const history = ADMIN_RESOURCES.find((resource) => resource.name === "deployment_events")!;
  expect(resourcePath(history)).toBe("/deployment_tokens/events");
  expect([history.canCreate, history.canEdit, history.canDelete]).toEqual([false, false, false]);
  expect(history.columns.map(({ key }) => key)).toEqual(["created_at", "action", "result", "peer_id", "token_id", "id"]);
  expect(history.filters?.map(({ name }) => name)).toEqual(["token_id", "peer_id", "action", "result", "from", "to"]);
  expect(history.filters?.find(({ name }) => name === "result")?.options?.map(({ value }) => value))
    .toEqual(["OK", "ERROR", "UNAUTHORIZED", "INVALID_INPUT", "ID_TAKEN"]);
});

it("retires address books and their deployment scopes from both consoles", () => {
  expect([...ADMIN_RESOURCES, ...MY_RESOURCES].map(resourcePath).filter((path) =>
    /address_book|\/tags?$/.test(path))).toEqual([]);
  const scopes = ADMIN_RESOURCES.find(({ name }) => name === "deployment_tokens")
    ?.fields.find(({ name }) => name === "scopes");
  expect(scopes?.defaultValue).toEqual(["deploy", "assign", "strategy_assign"]);
  expect(scopes?.options?.map(({ value }) => value)).toEqual(scopes?.defaultValue);
});
