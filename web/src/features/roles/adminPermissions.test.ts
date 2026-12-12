import { expect, it } from "vitest";
import {
  accessFor, availablePermissions, customize, customPayload, editableRole, roleMenus, togglePermission,
} from "./adminPermissions";
import { adminScope, draftRole, type NamedRole } from "./model";

const draft = { ...draftRole(), name: "Office" };
const original: NamedRole = {
  guid: "role", name: draft.name, note: "", type: 3,
  permissions: [257, 262, 513, 517, 519], user_groups: ["A"], device_groups: ["B"], unassigned: true,
};

it.each([
  { permissions: [257, 262], scope: "users" },
  { permissions: [513, 517, 519], scope: "devices" },
])("keeps legacy $scope roles with incompatible extra groups read-only but allows replacing deleted groups", ({ permissions, scope }) => {
  const legacy = { ...original, permissions, unassigned: false };
  expect(adminScope(legacy)).toBe("");
  expect(editableRole(legacy)).toBe(false);
  expect(customPayload({ ...draft, note: "new" }, accessFor(legacy), legacy)).toBeNull();
  const retired = { ...legacy, user_groups: [], device_groups: [] };
  expect(adminScope(retired)).toBe(scope);
  expect(editableRole(retired)).toBe(true);
});

it("limits each scope to supported permissions and keeps script access separate from console menus", () => {
  const permissions = availablePermissions(1);
  expect([...permissions].sort((a, b) => a - b)).toEqual([257, 262, 513, 515, 517, 519, 769, 1025, 1281, 1537, 2049]);
  expect(availablePermissions(2)).toEqual([257, 513, 517]);
  expect(availablePermissions(3)).toEqual([257, 262, 769, 513, 515, 517, 519, 1025]);
  expect(roleMenus(accessFor({ type: 1, permissions }))).toEqual(["auditRecords"]);
  expect(roleMenus(accessFor(original))).toEqual(["delegationTitle", "devices"]);
  expect(roleMenus(accessFor({ ...original, permissions: [257, 513, 515] }))).toEqual([]);
  expect(roleMenus(accessFor({ ...original, user_groups: [], device_groups: [] }))).toEqual([]);
});

it("keeps the selected template scope, enforces device read access and never sends groups for personal roles", () => {
  expect(customize({ ...draft, scope: "devices", groups: ["B"] })).toMatchObject({
    type: 3, permissions: [513, 517, 519], device_groups: ["B"],
  });
  const owned = togglePermission(accessFor({ type: 2 }), 517, true);
  expect(customPayload(draft, togglePermission(owned, 513, false))).toEqual({
    name: "Office", note: "", type: 2, permissions: [513, 517],
  });
  expect(customPayload(draft, togglePermission(owned, 262, true))).toBeNull();
  expect(customPayload(draft, owned, original)).toBeNull();
});

it("requires relevant groups and keeps the unassigned device scope distinct from device groups", () => {
  const scoped = accessFor({ permissions: [257, 513], unassigned: true });
  expect(customPayload(draft, scoped)).toBeNull();
  scoped.user_groups = ["A"];
  expect(customPayload(draft, scoped)).toMatchObject({ user_groups: ["A"], unassigned: true });
  expect(customPayload(draft, togglePermission(scoped, 1025, true))).toBeNull();
  const device_groups = Array.from({ length: 50 }, (_, index) => String(index));
  expect(customPayload(draft, { ...scoped, device_groups })).not.toBeNull();
  expect(customPayload(draft, { ...scoped, device_groups: [...device_groups, "51"] })).toBeNull();
});

it("patches only explicit changes and clears removed permissions with their scopes", () => {
  const access = accessFor(original);
  expect(customPayload({ ...draft, note: "new" }, access, original)).toEqual({ note: "new" });
  const devices = togglePermission(togglePermission(access, 257, false), 262, false);
  expect(customPayload(draft, devices, original)).toEqual({ permissions: [513, 517, 519], user_groups: [] });
  expect(customPayload(draft, accessFor(), original)).toEqual({
    permissions: [], user_groups: [], device_groups: [], unassigned: false,
  });
  expect(customPayload(draft, accessFor())).toBeNull();
  const future = { ...original, permissions: [513, 9999] };
  expect(editableRole(future)).toBe(false);
  expect(customPayload(draft, access, future)).toBeNull();
});
