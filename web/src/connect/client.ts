import type { ConsoleLaunch } from "./handoff";

export type Account = { guid: string; name: string; display_name?: string };
export type Device = { id: string; name: string; platform: string; time?: number; online?: boolean };
type Peer = {
  id: string;
  online?: boolean;
  note?: string;
  info?: { device_name?: string; os?: string };
  preference?: { alias?: string };
};
export type Challenge = { secret: string; tfa_type: "tfa_check" | "email_check" };

export const classic = "/webclient/index.html";
export const clientSession = "lumapier.web.session";
export const pageSize = 9;

export class StorageError extends Error {}

function requireStorage<T>(operation: () => T): T {
  try {
    return operation();
  } catch {
    throw new StorageError("Browser storage unavailable");
  }
}

export function preference(name: "language" | "appearance") {
  try { return localStorage.getItem("lumapier." + name); }
  catch { return null; }
}

export function savePreference(name: "language" | "appearance", value: string) {
  try { localStorage.setItem("lumapier." + name, value); }
  catch { /* Keep the preference in this tab when persistence is disabled. */ }
}

export type ConnectionMode = "control" | "watch";

export function prepareConnection(id: string, owner: string, lang: string, issuedAt = Date.now(), mode: ConnectionMode = "control") {
  if (!id || normalizeId(id) !== id || !owner || readSession()?.owner !== owner) throw new ClientError(401);
  if (mode !== "watch" && mode !== "control") throw new ClientError(400);
  const watch = mode === "watch";
  const payload = { id, owner, lang, issuedAt, viewOnly: watch ? true : undefined };
  // A cached pre-watch viewer must never find a control target for a watch request.
  requireStorage(() => {
    sessionStorage.removeItem("lumapier.connect");
    sessionStorage.removeItem("lumapier.connect.watch");
    sessionStorage.setItem(watch ? "lumapier.connect.watch" : "lumapier.connect", JSON.stringify(payload));
  });
  return watch ? "/webclient/viewer.html#watch" : "/webclient/viewer.html";
}

export function normalizeId(input: string) {
  const value = input.trim();
  const id = /^[\d ]+$/.test(value) ? value.replaceAll(" ", "") : value;
  return /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(id) ? id : "";
}

export function requestedId(hash: string) {
  try {
    if (hash.startsWith("#/?")) return normalizeId(new URLSearchParams(hash.slice(3)).get("id") || "");
    return hash.startsWith("#/") ? normalizeId(decodeURIComponent(hash.slice(2))) : "";
  } catch {
    return "";
  }
}

// A watch link pre-fills the form only. Ambiguous requests must not fall
// through to a normal connection or a classic guest session.
export function connectionEntry(hash: string): { kind: ConnectionMode; id: string } | { kind: "invalid" } | { kind: "guest" } {
  const query = hash.indexOf("?");
  const params = new URLSearchParams(query < 0 ? "" : hash.slice(query + 1));
  const modes = [...params.keys()].filter((key) => key.trim().toLowerCase() === "mode");
  if (modes.length) {
    const id = requestedId(hash);
    if (!hash.startsWith("#/?") || modes.length !== 1 || params.get("mode") !== "watch" ||
        params.has("share_token") || params.getAll("id").length !== 1 || !id) {
      return { kind: "invalid" };
    }
    return { kind: "watch", id };
  }
  if (hash.startsWith("#/?") && params.has("share_token")) return { kind: "guest" };
  return { kind: "control", id: requestedId(hash) };
}

export function formatId(id: string) {
  return /^\d+$/.test(id) ? id.replace(/\B(?=(\d{3})+(?!\d))/g, " ") : id;
}

export function recentKey(guid: string) {
  return "lumapier.recent." + guid;
}

export function clearRecent(guid: string) {
  requireStorage(() => localStorage.removeItem(recentKey(guid)));
}

export function recentDevices(guid: string): Device[] {
  try {
    const saved = JSON.parse(localStorage.getItem(recentKey(guid)) || "[]");
    if (Array.isArray(saved)) {
      return saved.filter((item) => item && typeof item.id === "string" && item.id && normalizeId(item.id) === item.id &&
        typeof item.name === "string" && typeof item.platform === "string" &&
        Number.isSafeInteger(item.time) && item.time > 0 && item.time < 8640000000000000).slice(0, pageSize);
    }
  } catch {
    // A corrupt browser history must not block a new connection.
  }
  return [];
}

export class ClientError extends Error {
  constructor(public status: number) { super("Web client request failed"); }
}

function savedSession() {
  return requireStorage(() => localStorage.getItem(clientSession));
}

function readSession() {
  const raw = savedSession();
  if (!raw) return null;
  try {
    const { owner, token } = JSON.parse(raw);
    if (typeof owner === "string" && owner && typeof token === "string" && token) return { owner, token };
  } catch { /* Sign in again when the saved session is malformed. */ }
  throw new ClientError(401);
}

async function request(path: string, body?: object, authenticated = true, signal?: AbortSignal) {
  const headers = new Headers({ "Content-Type": "application/json" });
  const session = authenticated ? readSession() : null;
  if (authenticated) {
    if (!session) throw new ClientError(401);
    headers.set("Authorization", "Bearer " + session.token);
  }
  const controller = new AbortController();
  const abort = () => controller.abort();
  if (signal?.aborted) abort();
  signal?.addEventListener("abort", abort);
  const timeout = setTimeout(abort, 15000);
  try {
    // Use only this site's client endpoints. Admin tokens are separate.
    const response = await fetch("/api/" + path, {
      method: body ? "POST" : "GET", headers, mode: "same-origin", redirect: "error",
      credentials: "omit", cache: "no-store", signal: controller.signal,
      body: body && JSON.stringify(body),
    });
    if (!response.ok) throw new ClientError(response.status);
    const data = await response.json();
    if (session) {
      const current = readSession();
      if (current?.owner !== session.owner || current.token !== session.token) throw new ClientError(401);
    }
    return data;
  } finally {
    clearTimeout(timeout);
    signal?.removeEventListener("abort", abort);
  }
}

export async function currentAccount(): Promise<Account | null> {
  const session = readSession();
  if (!session) return null;
  const account = await request("currentUser", {});
  if (account?.guid !== session.owner || !account.name) throw new ClientError(401);
  return account;
}

// Only a single, online device explicitly owned by this signed-in user is
// eligible. Group access, old servers and ambiguous results need manual review.
export async function matchesOwnedDevice(intent: ConsoleLaunch) {
  if (readSession()?.owner !== intent.owner) throw new ClientError(401);
  const path = "peers?scope=owned&status=1&current=1&pageSize=2&exact_id=" + encodeURIComponent(intent.id);
  const result = await request(path);
  if (result?.scope !== "owned" || result.total !== 1 ||
      !Array.isArray(result.data) || result.data.length !== 1) return false;
  const row = result.data[0];
  return row?.id === intent.id && row.owned === true && row.owner_guid === intent.owner &&
    row.status === 1 && row.online === true && row.row_id === intent.rowId;
}

export async function signIn(form: FormData, challenge?: Challenge): Promise<Account | Challenge> {
  const payload = challenge
    ? { secret: challenge.secret, [challenge.tfa_type === "tfa_check" ? "tfaCode" : "verificationCode"]: form.get("code") }
    : {
      type: "account", username: String(form.get("username")).trim(), password: form.get("password"),
      id: "webclient", deviceInfo: { name: "LumaPier Web", type: "web", os: navigator.platform },
    };
  const result = await request("login", payload, false);
  if (result.type === "email_check" && result.secret && ["email_check", "tfa_check"].includes(result.tfa_type)) {
    return { secret: result.secret, tfa_type: result.tfa_type };
  }
  if (result.type !== "access_token" || !result.access_token || !result.user?.guid) throw new ClientError(400);
  const { guid, name, display_name } = result.user;
  const account = { guid, name, display_name };
  requireStorage(() => localStorage.setItem(clientSession, JSON.stringify({ owner: guid, token: result.access_token })));
  return account;
}

export async function signOut() {
  const session = savedSession();
  try {
    await request("logout", {});
  } catch (error) {
    if (!(error instanceof ClientError && error.status === 401)) throw error;
  }
  if (session === savedSession()) requireStorage(() => localStorage.removeItem(clientSession));
}

export async function directory(page: number, signal?: AbortSignal): Promise<{ devices: Device[]; total: number }> {
  const path = "peers?scope=accessible&accessible=&status=1&current=" + page + "&pageSize=" + pageSize;
  const result = await request(path, undefined, true, signal);
  if (!Array.isArray(result.data) || !Number.isSafeInteger(result.total)) throw new ClientError(500);
  const devices = result.data.map((row: Peer) => ({
    id: row.id, name: row.preference?.alias || row.note || row.info?.device_name || "", platform: row.info?.os || "",
    ...(typeof row.online === "boolean" ? { online: row.online } : {}),
  }));
  return { devices, total: result.total };
}
