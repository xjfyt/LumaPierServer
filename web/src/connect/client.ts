export type Account = { guid: string; name: string; display_name?: string };
export type Device = { id: string; name: string; platform: string; time?: number };
type Peer = { id: string; note?: string; info?: { device_name?: string; os?: string } };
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

export function prepareConnection(id: string, owner: string, lang: string) {
  requireStorage(() => sessionStorage.setItem("lumapier.connect", JSON.stringify({ id, owner, lang })));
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

async function request(path: string, body?: object, authenticated = true, signal?: AbortSignal) {
  const headers = new Headers({ "Content-Type": "application/json" });
  if (authenticated) {
    const session = savedSession();
    let token: unknown;
    try { token = JSON.parse(session || "null")?.token; }
    catch { throw new ClientError(401); }
    if (typeof token !== "string" || !token) throw new ClientError(401);
    headers.set("Authorization", "Bearer " + token);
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
    return await response.json();
  } finally {
    clearTimeout(timeout);
    signal?.removeEventListener("abort", abort);
  }
}

export async function currentAccount(): Promise<Account | null> {
  if (!savedSession()) return null;
  const account = await request("currentUser", {});
  if (!account?.guid || !account.name) throw new ClientError(401);
  return account;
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
  const path = "peers?accessible=&status=1&current=" + page + "&pageSize=" + pageSize;
  const result = await request(path, undefined, true, signal);
  if (!Array.isArray(result.data) || !Number.isSafeInteger(result.total)) throw new ClientError(500);
  const devices = result.data.map((row: Peer) => ({
    id: row.id, name: row.note || row.info?.device_name || "", platform: row.info?.os || "",
  }));
  return { devices, total: result.total };
}
