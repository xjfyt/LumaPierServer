import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { getAuthSessionId, mustChangePassword } from "./auth";
import { apiGet } from "./api";
import { lumaPierNativeUri, openWebClientPeer, webClientPeerUrl } from "./rustdeskLinks";

vi.mock("./api", () => ({ apiGet: vi.fn() }));
vi.mock("./auth", () => ({ getAuthSessionId: vi.fn(), mustChangePassword: vi.fn() }));

const origin = "https://console.example";
const user = { guid: "42", route_names: ["MyPeer"], must_enroll_totp: false, must_change_password: false };
const tab = () => ({
  location: { origin, assign: vi.fn() },
  sessionStorage: { setItem: vi.fn(), removeItem: vi.fn() },
  closed: false,
  close: vi.fn(),
  opener: {} as unknown,
});
let popup: ReturnType<typeof tab>;
let source: ReturnType<typeof tab> & { open: ReturnType<typeof vi.fn> };

beforeEach(() => {
  popup = tab();
  source = { ...tab(), open: vi.fn().mockReturnValue(popup) };
  vi.stubGlobal("window", source);
  vi.mocked(getAuthSessionId).mockReturnValue("current");
  vi.mocked(mustChangePassword).mockReturnValue(false);
  vi.mocked(apiGet).mockResolvedValue(user);
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetAllMocks();
});

it("opens synchronously and puts only the device ID in the URL", async () => {
  const request = openWebClientPeer("DEV-01", "v1", 19);
  expect(source.open).toHaveBeenCalledWith("about:blank", "_blank");
  expect(popup.opener).toBeNull();
  expect(popup.location.assign).not.toHaveBeenCalled();
  await request;
  expect(apiGet).toHaveBeenCalledWith("/api/admin/user/current");
  const raw = popup.sessionStorage.setItem.mock.calls[0][1];
  expect(JSON.parse(raw)).toEqual({ id: "DEV-01", owner: "42", rowId: 19, issuedAt: expect.any(Number) });
  expect(source.sessionStorage.setItem).not.toHaveBeenCalled();
  expect(popup.location.assign).toHaveBeenCalledWith(origin + "/webclient/#/DEV-01");
  expect(popup.close).not.toHaveBeenCalled();
});

it("stages admin launches in the same tab when popups are blocked", async () => {
  vi.mocked(apiGet).mockResolvedValue({ ...user, route_names: ["*"] });
  source.open.mockReturnValue(null);
  await openWebClientPeer("00123", "v1", 12);
  expect(source.open).toHaveBeenCalledOnce();
  expect(source.sessionStorage.setItem).toHaveBeenCalledOnce();
  expect(source.location.assign).toHaveBeenCalledWith(origin + "/webclient/#/00123");
});

it("only prefills for older servers or grant lists without a row", async () => {
  vi.mocked(apiGet).mockResolvedValueOnce({ ...user, guid: undefined });
  await openWebClientPeer("Dev-A", "v1", 12);
  await openWebClientPeer("Dev-B", "v1");
  expect(popup.sessionStorage.setItem).not.toHaveBeenCalled();
  expect(popup.sessionStorage.removeItem).toHaveBeenCalledTimes(2);
  expect(popup.location.assign).toHaveBeenCalledWith(origin + "/webclient/#/Dev-A");
  expect(popup.location.assign).toHaveBeenCalledWith(origin + "/webclient/#/Dev-B");
});

it("clears an intent when same-tab navigation fails", async () => {
  source.open.mockReturnValue(null);
  source.location.assign.mockImplementation(() => { throw new Error("blocked"); });
  await expect(openWebClientPeer("Dev-C", "v1", 12)).rejects.toThrow("blocked");
  expect(source.sessionStorage.setItem).toHaveBeenCalledOnce();
  expect(source.sessionStorage.removeItem).toHaveBeenCalledTimes(2);
});

it("retains the v2 route without a launch intent", async () => {
  await openWebClientPeer("Dev-C", "v2", 12);
  expect(popup.location.assign).toHaveBeenCalledWith(origin + "/webclient2/#/?id=Dev-C");
  expect(popup.sessionStorage.setItem).not.toHaveBeenCalled();
  expect(apiGet).not.toHaveBeenCalled();
});

it.each([
  { must_enroll_totp: true }, { must_change_password: true }, { guid: "0" }, { guid: "abc" },
  { route_names: [] }, { route_names: ["MyPeer", "AuditReader"] },
  { route_names: ["DeviceGroupOperator"] }, { route_names: ["ScopedAdministrator"] },
])("rejects stale or restricted accounts and closes the blank tab %j", async (changes) => {
  vi.mocked(apiGet).mockResolvedValueOnce({ ...user, ...changes });
  await expect(openWebClientPeer("Dev-D", "v1", 12)).rejects.toThrow();
  expect(popup.close).toHaveBeenCalledOnce();
  expect(popup.sessionStorage.setItem).not.toHaveBeenCalled();
  expect(popup.location.assign).not.toHaveBeenCalled();
});

it("does not launch after an account switch or a failed refresh", async () => {
  vi.mocked(getAuthSessionId).mockReturnValueOnce("previous");
  await expect(openWebClientPeer("Dev-D", "v1", 12)).rejects.toThrow();
  vi.mocked(apiGet).mockRejectedValueOnce(new Error("offline"));
  await expect(openWebClientPeer("Dev-D", "v1", 12)).rejects.toThrow();
  expect(popup.close).toHaveBeenCalledTimes(2);
  expect(popup.sessionStorage.setItem).not.toHaveBeenCalled();
  expect(popup.location.assign).not.toHaveBeenCalled();
});

const owned = { id: "001234567", row_id: 9, user_id: 42 };

it("matches the installed app's HTTPS handoff and preserves case and leading zeros", () => {
  source.location.origin = "https://example.test:8443";
  expect(lumaPierNativeUri(owned, user)).toBe(
    "lumapier-desktop://handoff-v1/desktop/001234567?site=https%3A%2F%2Fexample.test%3A8443&account=42&row=9",
  );
  expect(lumaPierNativeUri({ ...owned, id: "Work-Desk" }, user)).toContain("/desktop/Work-Desk?");
});

it("omits native handoff when ownership, site or device identity is uncertain", () => {
  for (const change of [{ user_id: 43 }, { row_id: 0 }, { row_id: 2147483648 }, { id: "a.b" }]) {
    expect(lumaPierNativeUri({ ...owned, ...change }, user)).toBeNull();
  }
  expect(lumaPierNativeUri(owned, { ...user, route_names: ["AuditReader"] })).toBeNull();
  expect(lumaPierNativeUri(owned, { ...user, guid: undefined })).toBeNull();
  source.location.origin = "http://example.test";
  expect(lumaPierNativeUri(owned, user)).toBeNull();
});

it.each(["", " 123", "123 4", "../path", "123?password=abc", "127.0.0.1", "a#b", "A".repeat(65)])(
  "rejects malformed targets before opening a window %j", async (id) => {
    expect(lumaPierNativeUri({ ...owned, id }, user)).toBeNull();
    expect(() => webClientPeerUrl(id)).toThrow();
    await expect(openWebClientPeer(id, "v1", 12)).rejects.toThrow();
    expect(source.open).not.toHaveBeenCalled();
  },
);
