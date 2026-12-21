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

function renderShell(routeNames: string[], compact = false, path = destinationAfterLogin(routeNames)) {
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => key === "mode" ? "light" : key === "lumapier:sidebar" && compact ? "compact" : null,
  });
  return renderToStaticMarkup(
    <MemoryRouter initialEntries={[path]}>
      <AppShell isAdmin={hasAdminAccess(routeNames)} routeNames={routeNames} accountName="Demo" showTotpReminder={false} />
    </MemoryRouter>,
  );
}

function renderNavigation(routeNames: string[], compact = false) {
  const html = renderShell(routeNames, compact);
  const nav = html.split("<nav ")[1].split("</nav>")[0];
  const links = Array.from(nav.matchAll(/<a ([^>]+)>/g), (match) => match[1]);
  const active = links.filter((attrs) => attrs.includes('aria-current="page"'));
  expect(active).toHaveLength(1);
  expect(active[0]).toContain(`href="${destinationAfterLogin(routeNames)}"`);
  expect(links.every((attrs) => attrs.includes("aria-label="))).toBe(true);
  return links.map((attrs) => attrs.match(/href="([^"]+)"/)?.[1]);
}

it.each([false, true])("prioritizes operations for admins and owned devices for members (compact=%s)", (compact) => {
  const admin = renderNavigation(["*"], compact);
  expect(admin.slice(0, 3)).toEqual(["/overview", "/active_connection", "/device-admission"]);
  expect(admin).toEqual(expect.arrayContaining(["/peers", "/device_groups", "/users", "/groups", "/admin-roles", "/control-roles"]));
  expect(new Set(admin).size).toBe(admin.length);
  expect(admin.includes("/my/peer")).toBe(compact);
  expect(admin).not.toContain("/my/accessible");
  const personal = renderNavigation(["MyPeer"], compact);
  expect(personal.slice(0, 2)).toEqual(["/my/peer", "/my/accessible"]);
  for (const route of ["/overview", "/peers", "/users", "/groups", "/active_connection", "/device-admission"]) {
    expect(personal).not.toContain(route);
  }
  expect([...admin, ...personal].join(" ")).not.toMatch(/address_book|\/tags?\b/);
});

it("distinguishes operator workspaces and hides the profile link without permission", () => {
  const admin = renderShell(["*"]);
  const member = renderShell(["MyPeer"]);
  const restricted = renderShell(["DeviceGroupOperator"]);
  expect(admin).toContain('data-workspace="admin"');
  expect(admin).toContain("platformConsole");
  expect(member).toContain("personalConsole");
  expect(restricted).toContain("scopedConsole");
  expect(restricted).toContain("consoleRoleOperator");
  expect(restricted).not.toContain('href="/my"');
  expect(renderNavigation(["AuditReader", "DeviceGroupOperator", "ScopedAdministrator"], true))
    .toEqual(["/peers", "/delegated-admin", "/console-audit", "/login_log", "/audit_conn", "/audit_file", "/audit_alarm"]);
});

it("expands deployment history without selecting its parent link", () => {
  const html = renderShell(["*"], false, "/deployment_tokens/events");
  const nav = html.split("<nav ")[1].split("</nav>")[0];
  const active = Array.from(nav.matchAll(/<a ([^>]+)>/g), ([, attrs]) => attrs)
    .filter((attrs) => attrs.includes('aria-current="page"'));
  expect(active).toHaveLength(1);
  expect(active[0]).toContain('href="/deployment_tokens/events"');
  expect(nav).toContain('href="/deployment_tokens"');
});

it("only renders navigation for the assigned operator role", () => {
  expect(renderNavigation(["DeviceGroupOperator"])).toEqual(["/peers"]);
  expect(renderNavigation(["ScopedAdministrator"])).toEqual(["/delegated-admin"]);
  expect(renderNavigation(["AuditReader"])).toEqual([
    "/console-audit", "/login_log", "/audit_conn", "/audit_file", "/audit_alarm",
  ]);
});
