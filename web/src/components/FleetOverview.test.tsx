import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { expect, it, vi } from "vitest";
import { FleetChecks, FleetPresence, presenceSegments } from "./FleetOverview";
import { groupPresenceColumns } from "./DeviceGroupPresence";
import { ActivityTrend } from "./ActivityTrend";

vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: "en" } }),
}));

const totals = {
  devices: 10, online_devices: 6, offline_devices: 3, no_heartbeat_devices: 1,
  stale_devices: 2, disabled_devices: 1, ungrouped_devices: 3,
};

it("links the highest session count to its audit day and does not bridge missing reports", () => {
  const day = { sessions: 4, controllers: 2, devices: 3, logins: 1 };
  const trend = (last: string) => renderToStaticMarkup(<MemoryRouter>
    <ActivityTrend auditTimeZone="UTC" days={[
      { ...day, day: "2026-12-01" }, { ...day, day: last, sessions: 2 },
    ]} />
  </MemoryRouter>);
  const valid = trend("2026-12-02");
  expect(valid).toMatch(/trendTotal [^>]*>6</);
  expect(valid).toMatch(/trendAverage [^>]*>3</);
  expect(valid).toMatch(/trendPeak [^>]*>4<\/strong>[^<]*<a[^>]*href="\/audit_conn\?from=2026-12-01&amp;to=2026-12-01"/);
  const gap = trend("2026-12-03");
  expect(gap).toContain("trendInvalid");
  expect(gap).not.toContain("daily-chart");
  expect(gap).not.toContain("trendExport");
});

it("labels the actual period and disables export if the server ignores the selected range", () => {
  const days = Array.from({ length: 7 }, (_, i) => ({
    day: `2026-12-1${i}`, sessions: 0, controllers: 0, devices: 0, logins: 0,
  }));
  const html = renderToStaticMarkup(<MemoryRouter>
    <ActivityTrend days={days} range={30} changeRange={() => {}} />
  </MemoryRouter>);
  expect(html).toContain("trendMismatch");
  expect(html).toMatch(/aria-label="trendRange"[^>]*><button[^>]*aria-pressed="true"/);
  expect(html).toMatch(/aria-label="trendExport"[^>]*disabled/);
});

it("separates mutually exclusive presence counts from overlapping checks and links to each filter", () => {
  const html = renderToStaticMarkup(<MemoryRouter>
    <FleetPresence totals={totals} /><FleetChecks totals={totals} />
  </MemoryRouter>);
  expect(presenceSegments(totals)?.map((item) => item.count)).toEqual([6, 3, 1]);
  expect(html).toContain("60%");
  for (const filter of ["online=true", ...["offline", "unreported", "stale", "disabled", "ungrouped"].map((key) => "inspection=" + key)]) {
    expect(html).toContain(`href="/peers?${filter}"`);
  }
  expect(html).not.toContain("online=false");
});

it("does not manufacture missing totals or display an online rate for an empty fleet", () => {
  expect(presenceSegments({ devices: 5, online_devices: 2 })).toBeNull();
  expect(presenceSegments({ ...totals, devices: 11 })).toBeNull();
  const zero = { devices: 0, online_devices: 0, offline_devices: 0, no_heartbeat_devices: 0 };
  const html = renderToStaticMarkup(<MemoryRouter><FleetPresence totals={zero} /></MemoryRouter>);
  expect(html).toContain("—");
  expect(html).not.toMatch(/NaN|Infinity|0%/);
});

it("keeps group scope for every count and distinguishes absent data from an empty group", () => {
  function columns(presence?: Partial<typeof totals>) {
    return renderToStaticMarkup(<MemoryRouter>
      {groupPresenceColumns.map(({ key, render }) => <div key={key}>
        {render?.({ id: 31, name: "Branch", presence }, (key) => key)}
      </div>)}
    </MemoryRouter>);
  }
  const html = columns(totals);
  for (const suffix of ["online=true", "inspection=unreported", "inspection=offline", "inspection=stale", "inspection=disabled"]) {
    expect(html).toContain(`href="/peers?group_id=31&amp;${suffix}"`);
  }
  expect(columns()).not.toContain("groupNoDevices");
  expect(columns({ ...totals, online_devices: 15 })).not.toContain("href");
  expect(columns({ ...totals, devices: 0, online_devices: 0, offline_devices: 0, no_heartbeat_devices: 0, disabled_devices: 0, stale_devices: 0 }))
    .toContain("groupNoDevices");
});
