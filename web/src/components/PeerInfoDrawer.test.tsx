import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, expect, it, vi } from "vitest";
import { apiGet } from "../lib/api";
import { connectionAuditMessages } from "../locales/connectionAudit";
import { PeerInfoDrawer, PeerPanel } from "./PeerInfoDrawer";

const state = vi.hoisted(() => ({ admin: false, query: vi.fn() }));
vi.mock("react-router-dom", async (importOriginal) => ({
  ...await importOriginal<typeof import("react-router-dom")>(), useOutletContext: () => state.admin,
}));
vi.mock("@tanstack/react-query", () => ({ useQuery: state.query }));
vi.mock("../lib/auth", () => ({ getAuthSessionId: () => "session" }));
vi.mock("../lib/api", () => ({ apiGet: vi.fn() }));
vi.mock("../lib/adminTitle", () => ({ usePublicAdminConfig: () => ({ data: { timezone: "Asia/Shanghai" } }) }));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string, args?: { id?: string }) => key + (args?.id ? " " + args.id : ""),
    i18n: { language: "zh-CN" },
  }),
}));
vi.mock("@cloudflare/kumo/components/toast", () => ({ useKumoToastManager: () => ({ add: vi.fn() }) }));
vi.mock("./DeviceWakeControl", () => ({ DeviceWakeAction: () => <button>wake device</button> }));
vi.mock("./PeerQuickActions", () => ({
  PeerQuickActions: ({ scope }: { scope: string }) => <button>connect {scope}</button>,
}));
vi.mock("../features/roles/ConnectionPreview", () => ({ ConnectionPreview: () => <p>preview body</p> }));

const row = {
  row_id: 53, id: "001&x=2", alias: "Office", hostname: "Desk", group_name: "Finance",
  os: "Windows", username: "OS login", owner_id: 9, owner_name: "Manager", status: 2,
  uuid: "private-uuid", last_online_ip: "10.0.0.1", as_of: 300, last_online_time: 299,
};
const incoming = { id: 54, peer_id: row.id, from_peer: "mobile", created_at: "2026-12-18 21:00:00",
  end_status: "unknown", close_time: 0 };
const data = {
  connections: { entries: [incoming, { ...incoming, id: 32, from_peer: "older" }], has_more: true },
  presence: { entries: [{ id: 1, observed_at: 123, online: false }], has_more: false },
};

beforeEach(() => {
  state.admin = true;
  state.query.mockReset().mockReturnValue({ isSuccess: true, data });
});

function panel(scope?: "admin" | "my", patch: Record<string, unknown> = {}) {
  return renderToStaticMarkup(
    <MemoryRouter><PeerPanel row={{ ...row, ...patch }} scope={scope} onClose={vi.fn()} /></MemoryRouter>,
  );
}

it("keeps closed rows free of activity, polling, and strategy observers", () => {
  const html = renderToStaticMarkup(<PeerInfoDrawer row={row} scope="admin" />);
  expect(html).toContain('aria-haspopup="dialog"');
  expect(html).not.toContain('role="dialog"');
  expect(state.query).not.toHaveBeenCalled();
});

it("loads only one bounded summary, displays the newest records in console time and preserves exact links", async () => {
  const html = panel("admin");
  expect(state.query).toHaveBeenCalledOnce();
  const options = state.query.mock.calls[0][0];
  expect(options.queryKey).toEqual(["device-activity", "session", 53, row.id, 7]);
  const signal = new AbortController().signal;
  await options.queryFn({ signal });
  expect(apiGet).toHaveBeenCalledWith("/api/admin/peer/activity/53", { days: 7 }, signal);
  for (const text of [
    'role="dialog"', "Manager · #9", "Finance", "OS login", "online", "disabled", "connect admin",
    "wake device", "deviceActivityFrom mobile", "2026-12-19 05:00:00", "deviceActivityTimeout",
    "auditEndUnknown", "2+", 'aria-expanded="false"', "deviceShowTimeline", "auditRecords",
  ]) expect(html).toContain(text);
  expect(html).not.toMatch(/older|preview body|>cpu<|>memory</);
  for (const [path, field] of [
    ["active_connection", "peer_id"], ["audit_conn", "peer_id"], ["audit_conn", "from_peer"],
    ["audit_file", "peer_id"], ["audit_alarm", "device"],
  ]) expect(html).toContain(`href="/${path}?${field}=001%26x%3D2&amp;exact_${field}=true"`);
});

it.each([
  [false, "my"], [true, "my"], [false, "admin"], [false, undefined], [true, undefined],
] as const)("requires explicit inventory scope and full admin (admin=%s, scope=%s)", (admin, scope) => {
  state.admin = admin;
  const html = panel(scope);
  expect(state.query).not.toHaveBeenCalled();
  expect(html).not.toMatch(/Manager|deviceActivity|wake device|connect admin|connectionGrantPreview|audit_conn|auditRecords|effectiveStrategy/);
  if (scope === "my") expect(html).toContain("connect my");
  else expect(html).not.toMatch(/OS login|private-uuid|10\.0\.0\.1|connect my/);
});

it("does not fetch row-specific records for malformed inventory IDs", () => {
  for (const row_id of [true, 0, -1, 3.2, "3.2", null, Number.MAX_SAFE_INTEGER + 1]) {
    expect(panel("admin", { row_id })).not.toMatch(/deviceActivity|wake device|effectiveStrategy/);
  }
  expect(state.query).not.toHaveBeenCalled();
});

it("marks outbound sessions and never infers an active session from missing end times", () => {
  state.query.mockReturnValue({ isSuccess: true, data: {
    ...data, connections: { entries: [{ ...incoming, peer_id: "other", from_peer: row.id }], has_more: false },
  } });
  const html = panel("admin");
  expect(html).toContain("deviceActivityTo other");
  expect(html).not.toMatch(/auditReportedActive|deviceShowTimeline/);
});

it("does not show cached audit data on refresh failure", () => {
  state.query.mockReturnValue({ isSuccess: false, isError: true, data });
  const html = panel("admin");
  expect(html).toContain("retryLoad");
  expect(html).not.toContain("mobile");
});

it("supplies all new activity labels for each console language", () => {
  for (const messages of Object.values(connectionAuditMessages)) {
    for (const key of ["deviceLatestConnection", "deviceLatestPresence", "deviceShowTimeline",
      "deviceHideTimeline", "deviceIncoming", "deviceOutgoing"] as const) {
      expect(messages[key].trim()).not.toBe("");
    }
  }
});
