import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { PeerQuickActions } from "./PeerQuickActions";

vi.mock("../lib/api", () => ({ apiGet: vi.fn(), apiPost: vi.fn() }));
vi.mock("../lib/auth", () => ({
  currentUserQueryKey: () => ["self"], getAuthSessionId: () => "session", mustChangePassword: () => false,
}));
vi.mock("@tanstack/react-query", () => ({
  useQueryClient: () => ({ getQueryData: () => ({
    guid: "42", route_names: ["MyPeer"], must_change_password: false, must_enroll_totp: false,
  }) }),
}));
vi.mock("./DevicePreferences", () => ({ DevicePreferenceButton: () => <button>devicePreference</button> }));
vi.mock("react-i18next", () => ({ useTranslation: () => ({ t: (key: string) => key }) }));

const row = { id: "Dev-1", user_id: 42, alias: "Build", row_id: 15, as_of: 1000, last_online_time: 910, status: 1 };

beforeEach(() => { vi.stubGlobal("window", { location: { origin: "https://example.test" } }); });
afterEach(() => { vi.unstubAllGlobals(); });

it("offers named buttons for both clients and keeps sysinfo on the details screen", () => {
  const html = renderToStaticMarkup(<PeerQuickActions scope="my" row={row} />);
  expect(html).toContain('aria-label="remoteWeb · Build · Dev-1"');
  expect(html).toContain('aria-label="remoteNative · Build · Dev-1"');
  expect(html).not.toContain("refreshDeviceInfo");
  expect(html).toContain("devicePreference");
  expect(html).not.toContain("disabled=");
  const details = renderToStaticMarkup(<PeerQuickActions scope="admin" row={row} details />);
  expect(details).toContain("refreshDeviceInfo");
});

it("retains accessible names and ownership guards in compact admin rows", () => {
  const html = renderToStaticMarkup(<PeerQuickActions scope="admin" row={row} compact />);
  expect(html).toContain('aria-label="remoteWeb · Build · Dev-1"');
  expect(html).toContain('aria-label="remoteNative · Build · Dev-1"');
  const offline = renderToStaticMarkup(<PeerQuickActions scope="admin" row={{ ...row, user_id: 23, last_online_time: 1 }} compact />);
  expect(offline).toContain('title="remoteOffline"');
  expect(offline).toContain("aria-describedby=");
  expect(offline).not.toContain("remoteNative");
  expect(offline).toContain(" disabled=");
});

it("never exposes sysinfo refresh on grants, even if a row ID is present", () => {
  const html = renderToStaticMarkup(<PeerQuickActions scope="accessible" row={{ ...row, status: undefined }} details />);
  expect(html).toContain("remoteWeb");
  expect(html).not.toContain("remoteNative");
  expect(html).not.toContain("devicePreference");
  expect(html).not.toContain("refreshDeviceInfo");
  expect(html).not.toContain("disabled=");
});

it.each([
  [{ last_online_time: 909 }, "remoteOffline"], [{ status: 2 }, "remoteDisabled"],
  [{ last_online_time: null }, "remoteUnknownState"], [{ status: undefined }, "remoteUnknownState"],
] as const)("explains why both launch buttons are unavailable for %j", (patch, reason) => {
  const html = renderToStaticMarkup(<PeerQuickActions scope="my" row={{ ...row, ...patch }} />);
  expect(html).toContain(reason);
  // A disabled Kumo button with a title gets wrapped and loses its flex width.
  expect(html).not.toContain('title="remoteNativeHint"');
  expect(html.match(/ disabled=/g)).toHaveLength(2);
  expect(html.match(/aria-describedby=/g)).toHaveLength(2);
});

it("omits the native option for another account and rejects malformed IDs", () => {
  const other = renderToStaticMarkup(<PeerQuickActions scope="admin" row={{ ...row, user_id: 12 }} />);
  expect(other).toContain("remoteWeb");
  expect(other).not.toContain("remoteNative");
  const html = renderToStaticMarkup(<PeerQuickActions scope="my" row={{ ...row, id: "invalid/id" }} />);
  expect(html).toContain("remoteInvalidId");
  expect(html).not.toContain("remoteNative");
  expect(html).toContain(" disabled=");
});
