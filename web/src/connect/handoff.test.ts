import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { clientSession, currentAccount, matchesOwnedDevice, prepareConnection } from "./client";
import { clearConsoleLaunch, isFresh, stageConsoleLaunch, takeConsoleLaunch } from "./handoff";

function memoryStorage() {
  const data = new Map<string, string>();
  return {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => data.set(key, value),
    removeItem: (key: string) => data.delete(key),
  };
}

const key = "lumapier.console-launch.v1";
const intent = { id: "Desk_2", owner: "12", issuedAt: 100_000, rowId: 30 };
const row = { id: intent.id, owner_guid: "12", owned: true, row_id: 30, online: true, status: 1 };
const owned = { scope: "owned", data: [row], total: 1 };

beforeEach(() => {
  vi.stubGlobal("localStorage", memoryStorage());
  vi.stubGlobal("sessionStorage", memoryStorage());
  vi.stubGlobal("fetch", vi.fn());
  vi.spyOn(Date, "now").mockReturnValue(intent.issuedAt);
  localStorage.setItem(clientSession, JSON.stringify({ owner: "12", token: "web-fixture" }));
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("hands off a device hint once in the target tab, without credentials", () => {
  const popup = { sessionStorage: memoryStorage() } as unknown as Window;
  stageConsoleLaunch(popup, intent.id, intent.owner, intent.rowId);
  expect(takeConsoleLaunch("#/Desk_2")).toBeUndefined();
  vi.stubGlobal("sessionStorage", popup.sessionStorage);
  expect(JSON.parse(sessionStorage.getItem(key)!)).toEqual(intent);
  expect(takeConsoleLaunch("#/Desk_2")).toEqual(intent);
  expect(takeConsoleLaunch("#/Desk_2")).toBeUndefined();
  stageConsoleLaunch(popup, intent.id, intent.owner, intent.rowId);
  clearConsoleLaunch(popup);
  expect(takeConsoleLaunch("#/Desk_2")).toBeUndefined();
  expect(sessionStorage.getItem("lumapier.connect")).toBeNull();
  expect(fetch).not.toHaveBeenCalled();
});

it("drops stale, malformed, mismatched and shared hints even on reload", () => {
  for (const hash of ["#/Other", "#/?id=Desk_2", "#/?id=Desk_2&mode=watch", "#/?share_token=guest", ""]) {
    sessionStorage.setItem(key, JSON.stringify(intent));
    expect(takeConsoleLaunch(hash)).toBeUndefined();
    expect(takeConsoleLaunch("#/Desk_2")).toBeUndefined();
  }
  for (const changes of [{ issuedAt: 70_000 }, { issuedAt: 100_001 }, { rowId: undefined },
    { rowId: 0 }, { owner: "" }, { owner: "a" }, { id: "127.0.0.1" }, { id: "x/y" },
    { viewOnly: true }, { mode: "watch" }]) {
    const hint = { ...intent, ...changes };
    sessionStorage.setItem(key, JSON.stringify(hint));
    expect(takeConsoleLaunch("#/" + encodeURIComponent(hint.id))).toBeUndefined();
    expect(sessionStorage.getItem(key)).toBeNull();
  }
  expect(isFresh({ ...intent, issuedAt: 70_001 })).toBe(true);
});

it("checks web identity and scoped ownership without console credentials", async () => {
  vi.mocked(fetch).mockResolvedValueOnce(Response.json({ guid: "12", name: "Demo" }))
    .mockResolvedValueOnce(Response.json(owned));
  expect((await currentAccount())?.guid).toBe(intent.owner);
  expect(await matchesOwnedDevice(intent)).toBe(true);
  const [url, options] = vi.mocked(fetch).mock.calls[1];
  expect(url).toBe("/api/peers?scope=owned&status=1&current=1&pageSize=2&exact_id=Desk_2");
  expect(options).toMatchObject({ credentials: "omit", mode: "same-origin", redirect: "error", cache: "no-store" });
  expect(new Headers(options?.headers).get("authorization")).toBe("Bearer web-fixture");
});

it("requires an exact, unambiguous, owned and online device from this registration", async () => {
  for (const result of [{ ...owned, scope: undefined }, { ...owned, total: 2 },
    { ...owned, data: [row, row] }, { ...owned, data: [] },
    ...[{ id: "Desk_22" }, { status: 0 }, { online: false }, { owned: false }, { owner_guid: "13" }, { row_id: 31 }]
      .map((change) => ({ ...owned, data: [{ ...row, ...change }] }))]) {
    vi.mocked(fetch).mockResolvedValueOnce(Response.json(result));
    expect(await matchesOwnedDevice(intent)).toBe(false);
  }
});

it("rejects a different owner or a changed session while authentication is pending", async () => {
  vi.mocked(fetch).mockResolvedValueOnce(Response.json({ guid: "13", name: "Other" }))
    .mockResolvedValueOnce(Response.json(owned));
  await expect(currentAccount()).rejects.toMatchObject({ status: 401 });
  const pending = matchesOwnedDevice(intent);
  localStorage.setItem(clientSession, JSON.stringify({ owner: "13", token: "other-fixture" }));
  await expect(pending).rejects.toMatchObject({ status: 401 });
  await expect(matchesOwnedDevice(intent)).rejects.toMatchObject({ status: 401 });
  expect(() => prepareConnection(intent.id, intent.owner, "zh")).toThrow();
  expect(sessionStorage.getItem("lumapier.connect")).toBeNull();
  expect(fetch).toHaveBeenCalledTimes(2);
});
