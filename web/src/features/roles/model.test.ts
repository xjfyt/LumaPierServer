import { expect, it } from "vitest";
import { canAccessConsolePath } from "../../lib/access";
import { adminScope, draftRole, roleMemberPath, roleMembersPayload, rolePayload } from "./model";

it("keeps role administration in the administrator console", () => {
  for (const path of ["/admin-roles", "/control-roles"]) {
    expect(canAccessConsolePath(path, true)).toBe(true);
    for (const role of [undefined, "devices", "audit", "delegated"] as const) {
      expect(canAccessConsolePath(path, false, role)).toBe(false);
    }
  }
});

it("issues only a complete permission set for the selected group type", () => {
  const draft = { ...draftRole(), name: "Ops" };
  expect(rolePayload("admin", draft)).toBeNull();
  expect(rolePayload("admin", { ...draft, scope: "devices" })).toBeNull();
  const devices = rolePayload("admin", { ...draft, scope: "devices", groups: ["Lab"] });
  expect(devices).toEqual({
    name: "Ops", note: "", type: 3, permissions: [513, 517, 519], device_groups: ["Lab"], user_groups: [],
  });
  const users = rolePayload("admin", { ...draft, scope: "users", groups: ["Support"] });
  expect(users).toEqual({
    name: "Ops", note: "", type: 3, permissions: [257, 262], device_groups: [], user_groups: ["Support"],
  });
  const audit = rolePayload("admin", { ...draft, scope: "audit", groups: ["ignored"] });
  expect(audit).toEqual({ name: "Ops", note: "", type: 1, permissions: [1281] });
  expect(adminScope({ name: "Ops", note: "", guid: "1", type: 1, permissions: [1281, 513] })).toBe("");
  expect(adminScope({ name: "Own", note: "", guid: "2", type: 2, permissions: [513] })).toBe("");
  expect(adminScope({ name: "Fleet", note: "", guid: "3", type: 3, permissions: [513, 517, 519], unassigned: true })).toBe("");
});

it("uses separate membership fields and scopes removals to the specified role", () => {
  const draft = { ...draftRole(), name: "Support" };
  expect(rolePayload("control", draft)).toEqual({
    name: "Support", note: "", info: { deny_keyboard: false, deny_clipboard: false, deny_file: false },
  });
  expect(roleMembersPayload("admin", ["2"])).toEqual({ users: ["2"] });
  expect(roleMembersPayload("control", ["2"])).toEqual({ user_guids: ["2"] });
  expect(roleMemberPath("control", "role-1")).toBe("/api/control-roles/role-1/users");
});
