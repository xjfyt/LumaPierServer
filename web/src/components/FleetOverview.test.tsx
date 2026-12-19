import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { expect, it, vi } from "vitest";
import { groupPresenceColumns } from "./DeviceGroupPresence";

vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: "en" } }),
}));

const totals = {
  devices: 10, online_devices: 6, offline_devices: 3, no_heartbeat_devices: 1,
  stale_devices: 2, disabled_devices: 1, ungrouped_devices: 3,
};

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
