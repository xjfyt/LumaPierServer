import { normalizeId } from "./client";

// A tab-local hint that a console user clicked a device. This is never an
// authorization grant. Both the web client and the host authenticate normally.
const key = "lumapier.console-launch.v1";
const maxAge = 30_000;

export type ConsoleLaunch = {
  id: string;
  owner: string;
  issuedAt: number;
  rowId: number;
};

export function validConsolePeerId(id: unknown): id is string {
  return typeof id === "string" && !!id && normalizeId(id) === id && !/^\d+(\.\d+){3}$/.test(id);
}

function validOwner(owner: unknown): owner is string {
  return typeof owner === "string" && /^[1-9]\d{0,9}$/.test(owner);
}

function validRow(rowId: unknown): rowId is number {
  return typeof rowId === "number" && Number.isSafeInteger(rowId) && rowId > 0;
}

export function stageConsoleLaunch(target: Window, peerId: string, guid: string, rowId: number) {
  if (!validConsolePeerId(peerId) || !validOwner(guid) || !validRow(rowId)) throw new Error("Invalid console launch");
  // Access to another window's sessionStorage requires the same origin.
  const intent: ConsoleLaunch = { id: peerId, owner: guid, issuedAt: Date.now(), rowId };
  target.sessionStorage.setItem(key, JSON.stringify(intent));
}

// A newly opened tab may inherit the opener's sessionStorage.
export function clearConsoleLaunch(target: Window) {
  target.sessionStorage.removeItem(key);
}

export function isFresh(launch: ConsoleLaunch) {
  const age = Date.now() - launch.issuedAt;
  return Number.isSafeInteger(launch.issuedAt) && age >= 0 && age < maxAge;
}

// Consume before making any requests, including on malformed links or errors.
// Hashes, bookmarks and guest links alone can never trigger a connection.
export function takeConsoleLaunch(hash: string): ConsoleLaunch | undefined {
  try {
    const raw = sessionStorage.getItem(key);
    sessionStorage.removeItem(key);
    if (!raw) return;
    const intent = JSON.parse(raw);
    if (!validConsolePeerId(intent?.id) || !validOwner(intent.owner) || !validRow(intent.rowId) || !isFresh(intent)) return;
    // Watch links require an explicit action, never an automatic console launch.
    if ("viewOnly" in intent || "mode" in intent) return;
    if (hash !== "#/" + encodeURIComponent(intent.id)) return;
    return intent;
  } catch {
    return;
  }
}
