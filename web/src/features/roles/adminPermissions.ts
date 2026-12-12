import { adminProfiles, type NamedRole, type RoleDraft } from "./model";

export type Scope = 1 | 2 | 3;
export interface AdminAccess {
  type: Scope;
  permissions: number[];
  user_groups: string[];
  device_groups: string[];
  unassigned: boolean;
}

export const scopeNames = { 1: "roleAllResources", 2: "roleOwner", 3: "roleGrouped" } as const;
export const permissionGroups = {
  users: [257, 262, 769],
  devices: [513, 515, 517, 519, 1025],
  roleGlobalRead: [1281, 1537, 2049],
};

export function availablePermissions(type: Scope) {
  if (type === 2) return [257, 513, 517];
  const { users, devices, roleGlobalRead } = permissionGroups;
  return [...users, ...devices, ...(type === 1 ? roleGlobalRead : [])];
}

export function editableRole(role: Partial<NamedRole>) {
  if (!role.type || !Object.hasOwn(scopeNames, role.type) || !Array.isArray(role.permissions)) return false;
  if (role.type === 3 && role.permissions.length) {
    const access = accessFor(role);
    if (access.user_groups.length && !usesScope(access, "users")) return false;
    if ((access.device_groups.length || access.unassigned) && !usesScope(access, "devices")) return false;
  }
  const allowed = availablePermissions(role.type);
  return role.permissions.every((code) => allowed.includes(code))
    && (!role.permissions.includes(517) || role.permissions.includes(513))
    && (role.type === 3 || (!role.user_groups?.length && !role.device_groups?.length && !role.unassigned));
}

export function accessFor(role?: Partial<NamedRole>): AdminAccess {
  return {
    type: role?.type ?? 3, permissions: role?.permissions ?? [],
    user_groups: role?.user_groups ?? [], device_groups: role?.device_groups ?? [],
    unassigned: !!role?.unassigned,
  };
}

export function customize(draft: RoleDraft, role?: NamedRole): AdminAccess {
  if (!draft.scope) return accessFor(role);
  const profile = adminProfiles[draft.scope];
  return accessFor({
    type: profile.type, permissions: [...profile.permissions],
    user_groups: draft.scope === "users" ? draft.groups : [],
    device_groups: draft.scope === "devices" ? draft.groups : [],
  });
}

export function usesScope(access: AdminAccess, group: "users" | "devices") {
  return access.type === 3 && permissionGroups[group].some((code) => access.permissions.includes(code));
}

export function togglePermission(access: AdminAccess, code: number, enabled: boolean): AdminAccess {
  const selected = new Set(access.permissions);
  if (enabled) selected.add(code);
  else selected.delete(code);
  if (selected.has(517)) selected.add(513);
  const next = { ...access, permissions: [...selected].sort((a, b) => a - b) };
  if (!usesScope(next, "users")) next.user_groups = [];
  if (!usesScope(next, "devices")) {
    next.device_groups = [];
    next.unassigned = false;
  }
  return next;
}

export function roleMenus(access: AdminAccess) {
  const menus: string[] = [];
  if (access.type === 1 && access.permissions.includes(1281)) menus.push("auditRecords");
  if (access.type === 3) {
    for (const scope of ["users", "devices"] as const) {
      const groups = scope === "users" ? access.user_groups : access.device_groups;
      if (groups.length && adminProfiles[scope].permissions.every((code) => access.permissions.includes(code))) {
        menus.push(scope === "users" ? "delegationTitle" : "devices");
      }
    }
  }
  return menus;
}

function sameSelection<T>(before: T[], after: T[]) {
  return before.length === after.length && before.every((item) => after.includes(item));
}

export function customPayload(draft: RoleDraft, access: AdminAccess, role?: NamedRole) {
  const name = draft.name.trim();
  if (!name || !editableRole(access)) return null;
  if (role && (role.type !== access.type || !editableRole(role))) return null;
  const before = accessFor(role);
  const patch: Partial<NamedRole> = {};
  if (!role) patch.type = access.type;
  if (name !== role?.name) patch.name = name;
  if (draft.note !== role?.note) patch.note = draft.note;
  if (!role || !sameSelection(before.permissions, access.permissions)) patch.permissions = access.permissions;
  if (access.type === 3) {
    for (const key of ["user_groups", "device_groups"] as const) {
      const names = access[key];
      if (names.length > 50 || new Set(names).size !== names.length || names.some((item) => !item.trim())) return null;
      if (!sameSelection(before[key], names)) patch[key] = names;
    }
    if (before.unassigned !== access.unassigned) patch.unassigned = access.unassigned;
  }
  if (!role && !access.permissions.length) return null;
  if (patch.permissions || patch.user_groups || patch.device_groups || patch.unassigned !== undefined) {
    if (usesScope(access, "users") && !access.user_groups.length) return null;
    if (usesScope(access, "devices") && !access.device_groups.length &&
        (!access.unassigned || access.permissions.includes(1025))) return null;
  }
  return Object.keys(patch).length ? patch : null;
}
