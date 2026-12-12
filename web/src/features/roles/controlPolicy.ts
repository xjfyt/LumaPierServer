export const controlOptions = [
  ["deny_keyboard", "controlDenyKeyboard", "controlInteraction"],
  ["deny_remote_printer", "controlDenyPrinter", "controlInteraction"],
  ["deny_clipboard", "controlDenyClipboard", "controlInteraction"],
  ["deny_file", "controlDenyFile", "controlInteraction"],
  ["deny_audio", "controlDenyAudio", "controlMedia"],
  ["deny_camera", "controlDenyCamera", "controlMedia"],
  ["deny_terminal", "controlDenyTerminal", "controlSystem"],
  ["deny_tunnel", "controlDenyTunnel", "controlSystem"],
  ["deny_restart", "controlDenyRestart", "controlSystem"],
  ["deny_recording", "controlDenyRecording", "controlMedia"],
  ["deny_block_input", "controlDenyBlockInput", "controlSystem"],
  ["deny_remote_modify", "controlDenyRemoteModify", "controlSystem"],
  ["deny_privacy_mode", "controlDenyPrivacy", "controlMedia"],
] as const;

const original = { deny_keyboard: false, deny_clipboard: false, deny_file: false };
type ControlKey = (typeof controlOptions)[number][0];
export type ControlMode = "legacy" | "extended";
export type ControlRestrictions = typeof original & Partial<Record<ControlKey, boolean>>;
export interface ControlPolicy {
  personal: ControlRestrictions;
  role: { name: string; guid: string; enabled: boolean; info: ControlRestrictions } | null;
  effective: ControlRestrictions;
}

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function supportedControls(response: unknown): boolean {
  if (!record(response) || !Array.isArray(response.supported)) return false;
  const keys = new Set(response.supported);
  return response.supported.length === controlOptions.length && controlOptions.every(([key]) => keys.has(key));
}

export function emptyControls(mode: ControlMode): ControlRestrictions {
  const values: ControlRestrictions = { ...original };
  if (mode === "extended") for (const [key] of controlOptions) values[key] = false;
  return values;
}

export function validControls(value: unknown, mode: ControlMode): value is ControlRestrictions {
  if (!record(value)) return false;
  const keys = mode === "legacy" ? Object.keys(original) : controlOptions.map(([key]) => key);
  return Object.keys(value).length === keys.length && keys.every((key) => typeof value[key] === "boolean");
}

export function validControlRole(value: unknown, mode?: ControlMode): value is {
  guid: string; name: string; note: string; status: 0 | 1; info: ControlRestrictions;
} {
  return !!mode && record(value) && typeof value.guid === "string" && !!value.guid
    && typeof value.name === "string" && !!value.name && typeof value.note === "string"
    && (value.status === 0 || value.status === 1) && validControls(value.info, mode);
}

export function effectiveControls(personal: ControlRestrictions, role: ControlPolicy["role"]): ControlRestrictions {
  const values = { ...personal };
  if (role?.enabled) {
    for (const [key] of controlOptions) if (role.info[key]) values[key] = true;
  }
  return values;
}

export function sameControls(a: ControlRestrictions, b: ControlRestrictions) {
  return controlOptions.every(([key]) => a[key] === b[key]);
}

export function validPolicy(value: unknown, mode: ControlMode): value is ControlPolicy {
  if (!record(value) || !validControls(value.personal, mode) || !validControls(value.effective, mode)) return false;
  const role = value.role;
  if (role !== null && (!record(role) || typeof role.name !== "string" || typeof role.guid !== "string" || !role.guid
    || typeof role.enabled !== "boolean" || !validControls(role.info, mode))) return false;
  return sameControls(value.effective, effectiveControls(value.personal, role as ControlPolicy["role"]));
}

export function controlUpdate(mode: ControlMode, value: ControlRestrictions, before?: ControlRestrictions) {
  if (!validControls(value, mode) || (before !== undefined && !validControls(before, mode))) return null;
  if (mode === "legacy" || !before) return { info: value };
  // The original three switches are mandatory. Omit unchanged extensions and compare the full saved snapshot.
  const info = { ...value };
  for (const [key] of controlOptions) {
    if (!Object.hasOwn(original, key) && info[key] === before[key]) delete info[key];
  }
  return { info, expected_info: before };
}

export function restrictionLabels(value: ControlRestrictions, t: (label: string) => string) {
  return controlOptions.filter(([key]) => value[key]).map(([, label]) => t(label)).join(" · ") || t("roleNoRestrictions");
}
