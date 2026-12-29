import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  clearRecent, clientSession, connectionEntry, currentAccount, directory, formatId, normalizeId, pageSize,
  preference, prepareConnection, recentDevices, recentKey, requestedId, savePreference,
  signIn, signOut, StorageError,
} from "./client";
import { language } from "./messages";

const account = { guid: "fixture-a", name: "Demo" };
const session = JSON.stringify({ owner: account.guid, token: "fixture-only" });

function memoryStorage() {
  const entries = new Map<string, string>();
  return {
    getItem: (key: string) => entries.get(key) ?? null,
    setItem: (key: string, value: string) => entries.set(key, value),
    removeItem: (key: string) => entries.delete(key),
  };
}

beforeEach(() => {
  vi.stubGlobal("localStorage", memoryStorage());
  vi.stubGlobal("sessionStorage", memoryStorage());
  vi.stubGlobal("navigator", { language: "ru-RU", platform: "test" });
  vi.stubGlobal("fetch", vi.fn());
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe("web connection entry", () => {
  it("treats a watch link as a prefill, never as authorization", () => {
    expect(connectionEntry("#/?id=001%20234&mode=watch")).toEqual({ kind: "watch", id: "001234" });
    expect(connectionEntry("#/?mode=watch&id=Desk_2")).toEqual({ kind: "watch", id: "Desk_2" });
    expect(connectionEntry("#/?id=Desk_2")).toEqual({ kind: "control", id: "Desk_2" });
    expect(connectionEntry("#/Desk_2")).toEqual({ kind: "control", id: "Desk_2" });
    expect(connectionEntry("#/?share_token=guest")).toEqual({ kind: "guest" });
    expect(fetch).not.toHaveBeenCalled();
    expect(sessionStorage.getItem("lumapier.connect.watch")).toBeNull();
    expect(sessionStorage.getItem("lumapier.connect")).toBeNull();
  });

  it("rejects malformed and conflicting modes instead of opening control or classic", () => {
    for (const hash of ["#/?mode=watch", "#/?id=x%2Fy&mode=watch", "#/?id=1&id=2&mode=watch",
      "#/?id=1&mode=control&mode=watch", "#/?id=1&mode=", "#/?id=1&mode=watch&share_token=guest",
      "#/?id=1&mode=typo", "#/?id=1&Mode=watch", "#/Desk?mode=watch"]) {
      expect(connectionEntry(hash)).toEqual({ kind: "invalid" });
    }
  });

  it("isolates watch and control handoffs and clears stale targets in both directions", () => {
    const start = () => prepareConnection("Desk_A", account.guid, "en", 500, "watch");
    expect(start).toThrow();
    localStorage.setItem(clientSession, JSON.stringify({ owner: "other", token: "fixture-only" }));
    expect(start).toThrow();
    expect(sessionStorage.getItem("lumapier.connect.watch")).toBeNull();
    localStorage.setItem(clientSession, session);
    sessionStorage.setItem("lumapier.connect", "stale");
    expect(start()).toBe("/webclient/viewer.html#watch");
    expect(sessionStorage.getItem("lumapier.connect")).toBeNull();
    expect(localStorage.getItem("lumapier.connect.watch")).toBeNull();
    expect(JSON.parse(sessionStorage.getItem("lumapier.connect.watch")!)).toEqual({
      id: "Desk_A", owner: account.guid, lang: "en", issuedAt: 500, viewOnly: true,
    });
    expect(prepareConnection("Desk_B", account.guid, "en", 700)).toBe("/webclient/viewer.html");
    expect(sessionStorage.getItem("lumapier.connect.watch")).toBeNull();
    expect(JSON.parse(sessionStorage.getItem("lumapier.connect")!)).toEqual({
      id: "Desk_B", owner: account.guid, lang: "en", issuedAt: 700,
    });
  });

  it("does not fall back to a stale target if watch storage fails", () => {
    localStorage.setItem(clientSession, session);
    sessionStorage.setItem("lumapier.connect", "stale");
    sessionStorage.setItem("lumapier.connect.watch", "stale");
    sessionStorage.setItem = () => { throw new Error("Full"); };
    expect(() => prepareConnection("Desk_A", account.guid, "ru", 900, "watch")).toThrow(StorageError);
    expect(sessionStorage.getItem("lumapier.connect.watch")).toBeNull();
    expect(sessionStorage.getItem("lumapier.connect")).toBeNull();
  });

  it("prefills supported links without starting a session or dropping leading zeros", () => {
    expect(requestedId("#/001%20234%20567")).toBe("001234567");
    expect(requestedId("#/?id=Desk_A-2.example")).toBe("Desk_A-2.example");
    expect(formatId(normalizeId(" 001 234 567 "))).toBe("001 234 567");
    for (const hash of ["#/bad%2", "#/abc%20def", "#/?id=1%2F2", "#/" + "a".repeat(65), "#/"]) {
      expect(requestedId(hash)).toBe("");
    }
    expect(sessionStorage.getItem("lumapier.connect")).toBeNull();
    expect(fetch).not.toHaveBeenCalled();
  });

  it("waits for verification and a separate connect action before preparing the viewer", async () => {
    vi.mocked(fetch)
      .mockResolvedValueOnce(Response.json({ type: "email_check", tfa_type: "tfa_check", secret: "fixture" }))
      .mockResolvedValueOnce(Response.json({ type: "access_token", access_token: "fixture-only", user: account }));
    const challenge = await signIn(new FormData());
    expect(challenge).toEqual({ tfa_type: "tfa_check", secret: "fixture" });
    expect(localStorage.getItem(clientSession)).toBeNull();
    if (!("secret" in challenge)) throw new Error("Expected a challenge");
    const form = new FormData();
    form.set("code", "001234");
    await signIn(form, challenge);
    expect(localStorage.getItem(clientSession)).toBe(session);
    expect(sessionStorage.getItem("lumapier.connect")).toBeNull();
    prepareConnection("Desk_A", account.guid, "ru");
    expect(JSON.parse(sessionStorage.getItem("lumapier.connect")!)).toEqual({
      id: "Desk_A", owner: account.guid, lang: "ru", issuedAt: expect.any(Number),
    });
    expect(localStorage.getItem("lumapier.connect")).toBeNull();
  });

  it("keeps optional preferences usable and reports blocked session storage separately", async () => {
    const denied = () => { throw new DOMException("Storage blocked", "SecurityError"); };
    vi.stubGlobal("localStorage", { getItem: denied, setItem: denied });
    vi.stubGlobal("sessionStorage", { setItem: denied });
    expect(language()).toBe("ru");
    expect(preference("appearance")).toBeNull();
    expect(() => savePreference("language", "en")).not.toThrow();
    await expect(currentAccount()).rejects.toBeInstanceOf(StorageError);
    expect(() => prepareConnection("Desk_A", account.guid, "en")).toThrow(StorageError);
    expect(fetch).not.toHaveBeenCalled();
  });

  it("reports malformed saved sessions as expired and retains the session on a transient error", async () => {
    expect(await currentAccount()).toBeNull();
    localStorage.setItem(clientSession, "{");
    await expect(currentAccount()).rejects.toMatchObject({ status: 401 });
    expect(fetch).not.toHaveBeenCalled();
    localStorage.setItem(clientSession, session);
    vi.mocked(fetch).mockResolvedValueOnce(new Response(null, { status: 503 }))
      .mockResolvedValueOnce(Response.json(account));
    await expect(currentAccount()).rejects.toMatchObject({ status: 503 });
    expect(localStorage.getItem(clientSession)).toBe(session);
    expect(await currentAccount()).toEqual(account);
  });

  it("only shows presence supplied as an explicit boolean by the directory", async () => {
    localStorage.setItem(clientSession, session);
    vi.mocked(fetch).mockResolvedValueOnce(Response.json({
      total: 4, data: [{ id: "a", online: true }, { id: "b", online: false }, { id: "c" }, { id: "d", online: "false" }],
    }));
    const { devices } = await directory(1);
    expect(devices.map((device) => device.online)).toEqual([true, false, undefined, undefined]);
  });

  it("cancels obsolete directory requests and lets a new page load normally", async () => {
    localStorage.setItem(clientSession, session);
    vi.mocked(fetch).mockImplementationOnce((_url, options) => new Promise((_resolve, reject) => {
      options?.signal?.addEventListener("abort", () => reject(options.signal?.reason));
    })).mockResolvedValueOnce(Response.json({
      total: 10, data: [{ id: "Desk_A", info: { device_name: "Laptop", os: "Linux" } }],
    }));
    const controller = new AbortController();
    const pending = directory(1, controller.signal);
    controller.abort();
    await expect(pending).rejects.toMatchObject({ name: "AbortError" });
    await expect(directory(2)).resolves.toEqual({
      total: 10, devices: [{ id: "Desk_A", name: "Laptop", platform: "Linux" }],
    });
    expect(vi.mocked(fetch).mock.calls[1][0]).toBe("/api/peers?scope=accessible&accessible=&status=1&current=2&pageSize=" + pageSize);
  });

  it("keeps the timeout active while the response body is pending", async () => {
    vi.useFakeTimers();
    localStorage.setItem(clientSession, session);
    vi.mocked(fetch).mockImplementationOnce(async (_url, options) => ({
      ok: true,
      json: () => new Promise((_resolve, reject) => {
        options?.signal?.addEventListener("abort", () => reject(options.signal?.reason));
      }),
    } as Response));
    const pending = expect(directory(1)).rejects.toMatchObject({ name: "AbortError" });
    await vi.advanceTimersByTimeAsync(15000);
    await pending;
    expect(vi.getTimerCount()).toBe(0);
  });

  it("clears only the selected account’s recent devices in this browser", () => {
    localStorage.setItem(clientSession, session);
    const device = { id: "Desk_A", name: "Laptop", platform: "Linux", time: 123 };
    const recent = JSON.stringify([{ ...device, id: "" }, { ...device, time: -1 }, device]);
    localStorage.setItem(recentKey(account.guid), recent);
    localStorage.setItem(recentKey("fixture-b"), recent);
    expect(recentDevices(account.guid)).toEqual([device]);
    clearRecent(account.guid);
    expect(recentDevices(account.guid)).toEqual([]);
    expect(recentDevices("fixture-b")).toEqual([device]);
    expect(localStorage.getItem(clientSession)).toBe(session);
    expect(fetch).not.toHaveBeenCalled();
  });

  it("does not erase a newer session while an older sign-out is pending", async () => {
    localStorage.setItem(clientSession, session);
    vi.mocked(fetch).mockResolvedValueOnce(Response.json(null));
    const pending = signOut();
    const other = JSON.stringify({ owner: "fixture-b", token: "other-fixture" });
    localStorage.setItem(clientSession, other);
    await pending;
    expect(localStorage.getItem(clientSession)).toBe(other);
  });
});
