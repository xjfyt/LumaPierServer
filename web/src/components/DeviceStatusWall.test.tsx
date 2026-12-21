import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { DeviceStatusWall } from "./DeviceStatusWall";

vi.mock("@cloudflare/kumo/components/toast", () => ({ useKumoToastManager: () => ({ add: vi.fn() }) }));
vi.mock("react-i18next", () => ({ useTranslation: () => ({ t: (key: string) => key }) }));

it("offers the page total and independent heartbeat counts even when a status is absent", () => {
  const rows = [
    { id: "a", as_of: 1000, last_online_time: 910, status: 2 },
    { id: "b", as_of: 1000, last_online_time: 909, status: 1 },
    { id: "c", as_of: 1000, last_online_time: "945", status: 1 },
  ];
  const html = renderToStaticMarkup(<DeviceStatusWall rows={rows} updatedAt={0} />);
  const controls = html.slice(0, html.indexOf("</header>"));
  expect(controls).toContain('role="group" aria-label="wallPageFilter"');
  expect(controls.match(/aria-pressed="true"/g)).toHaveLength(1);
  expect(controls.replace(/<[^>]+>/g, "")).toContain("wallPageAll3online2offline1noHeartbeat0");
  expect(html).not.toContain("wallPageEmpty");
});

it("keeps a plain identity read-only and omits controls and access values not supplied by its scope", () => {
  const html = renderToStaticMarkup(<DeviceStatusWall rows={[{ id: "read-only" }]} updatedAt={0}
    renderIdentity={(row) => <span>{String(row.id)}</span>} />);
  expect(html).toContain("copy deviceId read-only");
  expect(html).not.toContain("wall-watch");
  expect(html).not.toContain("deviceAccessState");
  expect(html).not.toContain('aria-haspopup="dialog"');
});

it("uses only the remote actions supplied by the role-filtered list", () => {
  const rows = [{ id: "A" }, { id: "B" }];
  const plain = renderToStaticMarkup(<DeviceStatusWall rows={rows} updatedAt={0} />);
  expect(plain).not.toContain("quickActions");
  const html = renderToStaticMarkup(<DeviceStatusWall rows={rows} updatedAt={0}
    renderRemote={(row, t) => <button>{t("quickActions")} {String(row.id)}</button>} />);
  expect(html).toContain("quickActions A");
  expect(html).toContain("quickActions B");
});
