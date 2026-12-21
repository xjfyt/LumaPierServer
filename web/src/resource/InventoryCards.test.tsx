import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { InventoryCards } from "./InventoryCards";
import { fleetLabels } from "./fleetLabels";
import { fleetCardsEn, fleetCardsRu, fleetCardsZhCN } from "../locales/fleetCards";

const test = vi.hoisted(() => ({ language: "zh-CN" }));
vi.mock("react-i18next", () => ({ useTranslation: () => ({ t: (key: string) => key, i18n: test }) }));
vi.mock("../lib/api", () => ({ apiGet: vi.fn(), apiPost: vi.fn() }));
vi.mock("../lib/auth", () => ({
  currentUserQueryKey: () => ["user"], getAuthSessionId: () => "test", mustChangePassword: () => false,
}));
vi.mock("@tanstack/react-query", () => ({
  useQueryClient: () => ({ getQueryData: () => ({
    guid: "42", route_names: ["*"], must_change_password: false, must_enroll_totp: false,
  }) }),
}));
vi.mock("@cloudflare/kumo/components/toast", () => ({ useKumoToastManager: () => ({ add: vi.fn() }) }));
vi.mock("../components/DevicePreferences", () => ({ DevicePreferenceButton: () => null }));
vi.mock("../components/PeerInfoDrawer", () => ({
  PeerInfoDrawer: ({ row, scope }: { row: { id: string }; scope: string }) => <button>{scope}-{row.id}</button>,
}));

beforeEach(() => vi.stubGlobal("window", { location: { origin: "https://example.test" } }));
afterEach(() => vi.unstubAllGlobals());

const row = {
  id: "000666", row_id: 3, user_id: 42, owner_id: 42, owner_name: "Account",
  username: "private-os-login", alias: "Office", os: "Windows", version: "1.5", hostname: "Machine",
  group_id: 10, group_name: "Sales", as_of: 1000, last_online_time: 910, status: 1,
};

function render(patch: Record<string, unknown> = {}) {
  return renderToStaticMarkup(<InventoryCards rows={[{ ...row, ...patch }]} zone="UTC" filter={vi.fn()}
    checkbox={(index) => <input type="checkbox" aria-label={"select-" + index} />}
    actions={(device) => <button>{"edit-" + device.row_id}</button>} />);
}

it.each(["zh-CN", "en", "ru"])("exposes admin actions, ownership, filters, details and full IDs in %s", (language) => {
  test.language = language;
  const labels = fleetLabels(language);
  const html = render();
  expect(html).toContain('aria-label="Office · 000666"');
  expect(html).toContain("Windows · 1.5");
  expect(html).toContain("admin-000666");
  expect(html).toContain('aria-label="copy deviceId 000666"');
  expect(html).toContain(`aria-label="${labels.narrow} · ${labels.owner} · Account"`);
  expect(html).toContain(`aria-label="${labels.narrow} · targetDeviceGroup · Sales"`);
  expect(html).toContain("1970-01-01 00:15:10");
  expect(html).not.toContain("private-os-login");
  expect(html).toContain("select-0");
  expect(html).toContain("edit-3");
  expect(html).toContain("remoteNative");
  expect(html).toContain("remoteWeb");
  expect(html).not.toContain(" disabled=");
});

it("preserves authorization and disabled states independently of heartbeat presence", () => {
  test.language = "zh-CN";
  const other = render({ owner_id: 0, user_id: 0, owner_name: null, group_id: 0, group_name: "" });
  expect(other).toContain(fleetLabels("zh-CN").unassigned);
  expect(other).toContain("groupUnassigned");
  expect(other).not.toContain("remoteNative");
  expect(render({ status: 2 })).toContain("remoteDisabled");
  expect(render({ last_online_time: 909 })).toContain("remoteOffline");
  const none = render({ last_online_time: 0, alias: "", id: "123456789012345678901234" });
  expect(none).toContain("noHeartbeat");
  expect(none).toContain("Machine · 123456789012345678901234");
  expect(none).toContain("remoteUnknownState");
  expect(none.match(/ disabled=/g)).toHaveLength(2);
});

it("uses localized names for all supported card view selectors", () => {
  expect([fleetCardsZhCN, fleetCardsRu, fleetCardsEn].map((labels) => labels.deviceCards))
    .toEqual(["卡片", "Карточки", "Cards"]);
});
