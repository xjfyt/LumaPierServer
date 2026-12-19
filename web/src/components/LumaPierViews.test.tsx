import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import { consoleTitle } from "../lib/adminTitle";
import { DeviceStatusWall } from "./DeviceStatusWall";
import { FileAuditTotals } from "./FileAuditDetails";
import { ActivityTrend } from "./ActivityTrend";
import { ControlSummary } from "../features/roles/ControlSummary";
import { WelcomeConfiguration, type ClientConfiguration } from "./WelcomeConfiguration";

vi.mock("../lib/api", () => ({ apiGet: vi.fn() }));
vi.mock("@cloudflare/kumo/components/toast", () => ({ useKumoToastManager: () => ({ add: vi.fn() }) }));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    i18n: { language: "zh-CN" },
    t: (key: string, vars?: Record<string, string>) =>
      key === "pagePresence" ? `online=${vars?.online} offline=${vars?.offline} unknown=${vars?.unknown}` : key,
  }),
}));

afterEach(() => vi.useRealTimers());

it("keeps truncated file previews separate from partial, zero and unknown totals", () => {
  const totals = (row: Record<string, unknown>) => renderToStaticMarkup(<FileAuditTotals row={row} />);
  const full = totals({ file_count: 25, files_truncated: true, size_bytes: "2500", size_is_partial: false });
  expect(full).not.toContain("fileAuditPartialSize");
  expect(totals({ file_count: 3, size_bytes: "0", size_is_partial: true })).toContain("fileAuditPartialSize");
  expect(totals({ file_count: 1, size_bytes: "0" })).not.toContain("fileAuditSizeUnknown");
  expect(totals({ file_count: 1, size_bytes: null, size_is_partial: true })).toContain("fileAuditSizeUnknown");
});

it("shows current controls from the API separately from role-aware personal edits", () => {
  const personal = { deny_keyboard: false, deny_clipboard: true, deny_file: false };
  const info = { deny_keyboard: false, deny_clipboard: false, deny_file: true };
  const draft = { deny_keyboard: true, deny_clipboard: false, deny_file: false };
  const role = { guid: "demo", name: "Support", enabled: true, info };
  const view = renderToStaticMarkup(<ControlSummary policy={{
    personal, role, effective: { ...personal, deny_file: true },
  }} draft={draft} />);
  expect(view).toContain("Support · enabled");
  expect(view).toContain("controlDenyClipboard · controlDenyFile");
  expect(view).toContain("controlDenyKeyboard · controlDenyFile");
  const disabled = renderToStaticMarkup(<ControlSummary policy={{
    personal, role: { ...role, enabled: false }, effective: personal,
  }} draft={draft} />);
  expect(disabled).toContain("Support · disabled");
  expect(disabled).not.toContain("controlDenyFile");
  expect(disabled).toContain("controlDenyKeyboard");
});

it("keeps trend and audit links on the same calendar day in the server time zone", () => {
  const view = renderToStaticMarkup(<MemoryRouter>
    <ActivityTrend auditTimeZone="UTC" days={[
      { day: "2027-01-01", devices: 2, controllers: 1, logins: 3, sessions: 14 },
    ]} />
  </MemoryRouter>);
  expect(view).toContain('href="/audit_conn?from=2027-01-01&amp;to=2027-01-01"');
  expect(view).toContain("2027-01-01 · activitySessions 14 · auditConn");
});

it("omits unavailable activity and shows the server's daily dates, including zero-count days", () => {
  expect(renderToStaticMarkup(<ActivityTrend />)).toBe("");
  const view = renderToStaticMarkup(<ActivityTrend days={[
    { day: "2026-12-11", devices: 0, controllers: 0, logins: 0, sessions: 0 },
    { day: "2026-12-12", devices: 2, controllers: 1, logins: 3, sessions: 14 },
  ]} />);
  expect(view).toContain("12/11");
  expect(view).toContain("12/12");
  expect(view).toContain(">0<");
  expect(view).toContain(">14<");
  expect(view).not.toContain("NaN");
});

it("localizes the default branding while preserving a custom console title", () => {
  expect(consoleTitle("RustDesk Console", "LumaPierServer")).toBe("LumaPierServer");
  expect(consoleTitle("LumaPier Console", "LumaPierServer")).toBe("LumaPierServer");
  expect(consoleTitle("LumaPierServer", "LumaPierServer")).toBe("LumaPierServer");
  expect(consoleTitle("LumaPier", "LumaPierServer")).toBe("LumaPier");
  expect(consoleTitle("  Team Console  ", "LumaPierServer")).toBe("Team Console");
});

const config: ClientConfiguration = {
  id_server: "id.example.invalid", relay_server: "relay.example.invalid",
  api_server: "https://api.example.invalid", key: "public-key",
  encoded_config: "import-value", filename_hint: "test.exe", mobile_config_text: "config=import-value",
};

function configuration(data: ClientConfiguration) {
  return renderToStaticMarkup(<MemoryRouter><WelcomeConfiguration config={data} /></MemoryRouter>);
}

it("shows the server's public client settings and omits unusable import links when setup is incomplete", () => {
  const view = configuration(config);
  for (const value of [config.id_server, config.relay_server, config.api_server, config.key, config.encoded_config, config.filename_hint]) {
    expect(view).toContain(value);
  }
  expect(view).toContain("/zh-cn/self-host/client-configuration/");
  for (const data of [{ ...config, id_server: "" }, { ...config, key: " " }]) {
    const incomplete = configuration(data);
    expect(incomplete).toContain("clientSetupRequired");
    expect(incomplete).not.toContain(config.encoded_config);
    expect(incomplete).not.toContain(config.filename_hint);
    expect(incomplete).not.toContain("<figure");
  }
});

it("counts only the displayed devices and preserves the role-specific detail renderer", () => {
  vi.useFakeTimers();
  const now = 1_800_000_000;
  vi.setSystemTime(now * 1000);
  const rows = [
    { id: "a", alias: "Desk A", group_id: 1, group_name: "Design", last_online_time: now - 90 },
    { id: "b", hostname: "Desk B", group_id: 324, group_name: "", last_online_time: String(now - 91) },
    { id: "c", group_id: 0, last_online_time: 0 },
    { id: "d", last_online_time: null },
  ];
  const wall = renderToStaticMarkup(
    <DeviceStatusWall rows={rows} updatedAt={now * 1000} timeZone="UTC"
      renderIdentity={(row) => <button>{`details-${row.id}`}</button>} />,
  );
  expect(wall).toContain("online=1 offline=1 unknown=2");
  for (const value of ["Desk A", "Desk B", "Design", ">324<", "groupUnassigned", "details-a", "details-d", "noHeartbeat"]) expect(wall).toContain(value);
});

it("uses the server cutoff despite browser clock skew and separates heartbeat from access", () => {
  vi.useFakeTimers();
  const as_of = 1_800_000_000;
  for (const offset of [-120, 120]) {
    vi.setSystemTime((as_of + offset) * 1000);
    const wall = renderToStaticMarkup(
      <DeviceStatusWall rows={[
        { id: "a", row_id: 12, status: 2, as_of, last_online_time: as_of - 90 },
        { id: "b", row_id: 14, status: 1, as_of, last_online_time: as_of - 91 },
      ]} updatedAt={as_of * 1000} timeZone="UTC"
        renderWatch={(row) => <button>{`watch-${row.row_id}`}</button>} />,
    );
    expect(wall).toContain("online=1 offline=1 unknown=0");
    expect(wall).toContain("watch-12");
    expect(wall).toContain("watch-14");
    expect(wall).toContain(">disabled<");
    expect(wall).toContain(">enabled<");
  }
});
