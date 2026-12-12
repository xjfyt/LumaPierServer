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

it("exposes only the read-only authorized device fields to the accessible-device view", () => {
  const list = MY_RESOURCES.find((resource) => resource.name === "accessible_peer");
  expect(list).toBeDefined();
  if (!list) return;
  expect(resourcePath(list)).toBe("/my/accessible");
  expect(list.api).toBe("/api/admin/my/peer/accessible");
  expect([list.canCreate, list.canEdit, list.canDelete]).toEqual([false, false, false]);
  expect(list.rowActions).toBeUndefined();
  expect(list.columns.map(({ key }) => key)).toEqual(["id", "presence", "alias", "os", "group_id", "last_online_time"]);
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
