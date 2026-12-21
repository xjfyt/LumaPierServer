import { clearConsoleLaunch, stageConsoleLaunch, validConsolePeerId } from "../connect/handoff";
import { getAuthSessionId, mustChangePassword } from "./auth";
import { hasAdminAccess, restrictedConsoleRole } from "./access";
import { apiGet } from "./api";

export type WebClientVersion = "v1" | "v2";

export const DEFAULT_WEB_CLIENT_VERSION: WebClientVersion = "v1";

interface WebClientCapabilities {
  v1: boolean;
  v2: boolean;
  preferred: WebClientVersion;
}

let capabilitiesPromise: Promise<WebClientCapabilities> | null = null;

function normalizeVersion(value: unknown): WebClientVersion {
  return value === "v2" ? "v2" : "v1";
}

export async function getWebClientCapabilities(): Promise<WebClientCapabilities> {
  if (!capabilitiesPromise) {
    capabilitiesPromise = apiGet<Partial<WebClientCapabilities>>(
      "/api/admin/config/webclient-capabilities",
    )
      .then((capabilities) => {
        const v2 = Boolean(capabilities.v2);
        return {
          v1: capabilities.v1 !== false,
          v2,
          preferred: v2 ? normalizeVersion(capabilities.preferred) : "v1",
        };
      })
      .catch(() => ({ v1: true, v2: false, preferred: "v1" }));
  }
  return capabilitiesPromise;
}

export async function getPreferredWebClientVersion() {
  return (await getWebClientCapabilities()).preferred;
}

export interface CurrentAccount {
  guid?: string;
  must_change_password: boolean;
  must_enroll_totp: boolean;
  route_names: string[];
}

export { validConsolePeerId };

function mayLaunch(account: CurrentAccount | undefined): account is CurrentAccount {
  const routes = account?.route_names;
  return !!account && Array.isArray(routes) && !restrictedConsoleRole(routes)
    && (hasAdminAccess(routes) || routes.includes("MyPeer"))
    && account.must_change_password === false && account.must_enroll_totp === false;
}

function encodedId(id: string) {
  if (!validConsolePeerId(id)) throw new Error("Invalid device ID");
  return encodeURIComponent(id);
}

export async function openWebClientPeer(
  peerId: string,
  version?: WebClientVersion,
  rowId?: number,
) {
  const session = getAuthSessionId();
  if (!validConsolePeerId(peerId) || !session || mustChangePassword()) throw new Error("Launch unavailable");

  // Open during the user gesture. Fall back to this tab if popups are blocked.
  const popup = window.open("about:blank", "_blank");
  const target = popup ?? window;
  try {
    if (popup) popup.opener = null;
    // A new tab can inherit sessionStorage from the opener.
    clearConsoleLaunch(target);
    const selectedVersion = version ?? (await getPreferredWebClientVersion());
    const account = selectedVersion === "v1"
      ? await apiGet<CurrentAccount>("/api/admin/user/current") : undefined;
    if (popup?.closed) return;
    if (getAuthSessionId() !== session || mustChangePassword()) throw new Error("Session changed");
    if (selectedVersion === "v1") {
      if (!mayLaunch(account)) throw new Error("Launch unavailable");
      // Older servers and the grants view can prefill an ID only. The viewer
      // independently checks identity, ownership and row before dialing.
      if (account.guid !== undefined && rowId !== undefined) {
        stageConsoleLaunch(target, peerId, account.guid, rowId);
      }
    }
    target.location.assign(webClientPeerUrl(peerId, selectedVersion));
  } catch (error) {
    if (!popup) {
      try { clearConsoleLaunch(window); } catch { /* Storage may be disabled. */ }
    }
    popup?.close();
    throw error;
  }
}

export function webClientBasePath(
  version: WebClientVersion = DEFAULT_WEB_CLIENT_VERSION,
) {
  return version === "v2" ? "/webclient2/" : "/webclient/";
}

export function webClientPeerUrl(
  peerId: string,
  version: WebClientVersion = DEFAULT_WEB_CLIENT_VERSION,
) {
  const origin = window.location.origin.replace(/\/+$/, "");
  const safeId = encodedId(peerId);
  const hash = version === "v2" ? `#/?id=${safeId}` : `#/${safeId}`;
  return `${origin}${webClientBasePath(version)}${hash}`;
}

// Route to the independent desktop handler. A legacy installation may still
// own the old scheme, which must not receive new desktop requests.
export function lumaPierNativeUri(row: Record<string, unknown>, account?: CurrentAccount) {
  if (!mayLaunch(account) || typeof account.guid !== "string"
    || !/^[1-9]\d{0,9}$/.test(account.guid) || Number(account.guid) > 0x7fffffff
    || row.user_id !== Number(account.guid) || !validConsolePeerId(row.id) || row.id.includes(".")
    || typeof row.row_id !== "number" || !Number.isInteger(row.row_id)
    || row.row_id < 1 || row.row_id > 0x7fffffff) return null;
  const site = window.location.origin;
  if (!site.startsWith("https://")) return null;
  const query = new URLSearchParams({ site, account: account.guid, row: String(row.row_id) });
  return `lumapier-desktop://handoff-v1/desktop/${row.id}?${query}`;
}
