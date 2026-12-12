import { isAxiosError } from "axios";
import { apiGet, apiPut } from "../../lib/api";
import { rolePath, type NamedRole } from "./model";
import {
  controlUpdate, sameControls, supportedControls, validControlRole, validControls, validPolicy,
  type ControlMode, type ControlPolicy, type ControlRestrictions,
} from "./controlPolicy";

export const changedControls = "Control permissions changed. Reload and try again.";

export async function controlMode(signal?: AbortSignal): Promise<ControlMode> {
  try {
    const response = await apiGet<unknown>("/api/admin/control-capabilities", undefined, signal);
    if (!supportedControls(response)) throw new Error("controlInvalid");
    return "extended";
  } catch (error) {
    if (isAxiosError(error) && error.response?.status === 404) return "legacy";
    throw error;
  }
}

// Status, membership and legacy writes cannot compare snapshots on the server.
export async function checkControlRole(before: NamedRole, mode?: ControlMode) {
  if (!validControlRole(before, mode)) throw new Error("controlInvalid");
  const live = await apiGet<unknown>(`${rolePath("control")}/${encodeURIComponent(before.guid)}`);
  if (!validControlRole(live, mode) || live.guid !== before.guid || live.status !== before.status
    || live.name !== before.name || live.note !== before.note || !sameControls(live.info, before.info)) {
    throw new Error(changedControls);
  }
}

export interface UserControls {
  mode: ControlMode;
  personal: ControlRestrictions;
  policy?: ControlPolicy;
}

async function savedControls(url: string, mode: ControlMode, signal?: AbortSignal): Promise<UserControls> {
  try {
    const policy = await apiGet<unknown>(`${url}/effective`, undefined, signal);
    if (!validPolicy(policy, mode)) throw new Error("controlInvalid");
    return { mode, personal: policy.personal, policy };
  } catch (error) {
    if (mode !== "legacy" || !isAxiosError(error) || error.response?.status !== 404) throw error;
    const personal = await apiGet<unknown>(url, undefined, signal);
    if (!validControls(personal, mode)) throw new Error("controlInvalid");
    return { mode, personal };
  }
}

export async function userControls(url: string, signal: AbortSignal) {
  return savedControls(url, await controlMode(signal), signal);
}

export async function saveUserControls(url: string, current: UserControls, value: ControlRestrictions) {
  const update = controlUpdate(current.mode, value, current.personal);
  if (!update) throw new Error("controlInvalid");
  const latest = await savedControls(url, current.mode);
  const before = current.policy?.role;
  const after = latest.policy?.role;
  if (!sameControls(latest.personal, current.personal) || !!current.policy !== !!latest.policy
    || before?.guid !== after?.guid || before?.enabled !== after?.enabled
    || (before && after && !sameControls(before.info, after.info))) throw new Error(changedControls);
  return apiPut(url, update.expected_info ? { ...update.info, expected_info: update.expected_info } : update.info);
}
