import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import { consoleTitle } from "../lib/adminTitle";
import { DeviceStatusWall } from "./DeviceStatusWall";
import { ActivityTrend } from "./ActivityTrend";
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
  expect(consoleTitle("RustDesk Console", "光渡 LumaPier")).toBe("光渡 LumaPier");
  expect(consoleTitle("  Team Console  ", "光渡 LumaPier")).toBe("Team Console");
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
