export type RoleKind = "admin" | "control";
export type AdminScope = "audit" | "devices" | "users";
export const rolePath = (kind: RoleKind) => `/api/${kind}-roles`;
export const roleMemberPath = (kind: RoleKind, guid: string) =>
  `${rolePath(kind)}/${encodeURIComponent(guid)}/users`;

export const controlOptions = [
  ["deny_keyboard", "controlDenyKeyboard"],
  ["deny_clipboard", "controlDenyClipboard"],
  ["deny_file", "controlDenyFile"],
] as const;

export type ControlRestrictions = Record<(typeof controlOptions)[number][0], boolean>;

export interface ControlPolicy {
  personal: ControlRestrictions;
  role: { name: string; guid: string; enabled: boolean; info: ControlRestrictions } | null;
  effective: ControlRestrictions;
}

export interface NamedRole {
  guid: string;
  name: string;
  note: string;
  type?: 1 | 2 | 3;
  unassigned?: boolean;
  permissions?: number[];
  device_groups?: string[];
  user_groups?: string[];
  status?: 0 | 1;
  info?: ControlRestrictions;
}

export interface RolePage<T> {
  total: number;
  data: T[];
}

export interface RoleDraft {
  name: string;
  note: string;
  scope: AdminScope | "";
  groups: string[];
  info: ControlRestrictions;
}

// Matches the complete permission sets accepted by services/pro_roles.rs.
export const adminProfiles = {
  audit: { type: 1, permissions: [1281], label: "consoleRoleAuditReader", hint: "roleAuditHint" },
  devices: { type: 3, permissions: [513, 517, 519], label: "consoleRoleOperator", hint: "roleDevicesHint" },
  users: { type: 3, permissions: [257, 262], label: "roleGroupOperator", hint: "roleUsersHint" },
} as const;

export const adminScopes = Object.keys(adminProfiles) as AdminScope[];

export function adminScope(role: NamedRole): AdminScope | "" {
  if (role.unassigned) return "";
  return adminScopes.find((key) => {
    if ((key !== "users" && role.user_groups?.length) || (key !== "devices" && role.device_groups?.length)) return false;
    const profile = adminProfiles[key];
    return role.type === profile.type && profile.permissions.length === role.permissions?.length
      && profile.permissions.every((code) => role.permissions?.includes(code));
  }) ?? "";
}

export function draftRole(role?: NamedRole): RoleDraft {
  const scope = role ? adminScope(role) : "";
  return {
    name: role?.name ?? "",
    note: role?.note ?? "",
    scope,
    groups: (scope === "devices" ? role?.device_groups : role?.user_groups) ?? [],
    info: role?.info ?? { deny_keyboard: false, deny_clipboard: false, deny_file: false },
  };
}

export function rolePayload(kind: RoleKind, draft: RoleDraft) {
  const common = { name: draft.name.trim(), note: draft.note };
  if (!common.name) return null;
  if (kind === "control") return { ...common, info: draft.info };
  const scope = draft.scope;
  if (!scope) return null;
  const { type, permissions } = adminProfiles[scope];
  if (scope === "audit") return { ...common, type, permissions };
  if (!draft.groups.length || draft.groups.length > 50) return null;
  return {
    ...common, type, permissions,
    user_groups: scope === "users" ? draft.groups : [],
    device_groups: scope === "devices" ? draft.groups : [],
  };
}

export function roleMembersPayload(kind: RoleKind, ids: string[]) {
  return kind === "admin" ? { users: ids } : { user_guids: ids };
}
