import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import { destinationAfterLogin, hasAdminAccess } from "../lib/access";
import { AppShell } from "./AppShell";

vi.mock("../i18n", () => ({ default: { language: "en" } }));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: "en" } }),
}));
vi.mock("../lib/adminTitle", () => ({
  AppTitle: () => null,
  useAppBranding: () => ({ title: "LumaPier", logoUrl: "/lumapier.svg" }),
}));
vi.mock("../features/self-signed-client/api", () => ({
  useFeatures: () => ({}),
  selfSignedEnabled: () => false,
}));
vi.mock("../lib/unreadMessages", () => ({ useUnreadMessages: () => ({}) }));

afterEach(() => { vi.unstubAllGlobals(); });

function renderNavigation(routeNames: string[], compact = false) {
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => key === "mode" ? "light" : key === "lumapier:sidebar" && compact ? "compact" : null,
  });
  const html = renderToStaticMarkup(
    <MemoryRouter initialEntries={[destinationAfterLogin(routeNames)]}>
      <AppShell isAdmin={hasAdminAccess(routeNames)} routeNames={routeNames} accountName="Demo" showTotpReminder={false} />
    </MemoryRouter>,
  );
  const nav = html.split("<nav ")[1].split("</nav>")[0];
  const links = Array.from(nav.matchAll(/<a ([^>]+)>/g), (match) => match[1]);
  expect(links.filter((attrs) => attrs.includes('aria-current="page"'))).toEqual([links[0]]);
  expect(links.every((attrs) => attrs.includes("aria-label="))).toBe(true);
  return links.map((attrs) => attrs.match(/href="([^"]+)"/)?.[1]);
}

it.each([false, true])("puts device pages first and removes retired inventory links (compact=%s)", (compact) => {
  const admin = renderNavigation(["*"], compact);
  expect(admin.slice(0, 3)).toEqual(["/peers", "/my/peer", "/overview"]);
  expect(admin).not.toContain("/my/accessible");
  const personal = renderNavigation(["MyPeer"], compact);
  expect(personal.slice(0, 2)).toEqual(["/my/peer", "/my/accessible"]);
  expect(personal).not.toContain("/peers");
  expect([...admin, ...personal].join(" ")).not.toMatch(/address_book|\/tags?\b/);
});

it("only renders navigation for the assigned operator role", () => {
  expect(renderNavigation(["DeviceGroupOperator"])).toEqual(["/peers"]);
  expect(renderNavigation(["ScopedAdministrator"])).toEqual(["/delegated-admin"]);
  expect(renderNavigation(["AuditReader"])).toEqual([
    "/console-audit", "/login_log", "/audit_conn", "/audit_file", "/audit_alarm",
  ]);
});
