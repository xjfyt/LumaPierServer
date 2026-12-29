import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { DesktopOverview } from "./DesktopOverview";

vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: "en" } }),
}));

const live = { online_devices: 8, active_sessions: 3, watch_sessions: 1, used_slots: 4, slot_limit: 96 };

it("labels desktop counts separately and displays view-only sessions as a subset", () => {
  const html = renderToStaticMarkup(<DesktopOverview snapshot={live} />);
  expect(html).toContain("opsDesktopSource");
  expect(html).toContain("opsDesktopHint");
  expect(html.match(/<dd[^>]*>([^<]*)<\/dd>/g)?.map((row) => row.replace(/<[^>]+>/g, "")))
    .toEqual(["8", "3", "1", "4 / 96"]);
});

it("distinguishes an older server, unavailable data and a genuinely idle desktop channel", () => {
  expect(renderToStaticMarkup(<DesktopOverview />)).toBe("");
  for (const snapshot of [null, { ...live, watch_sessions: 5 }, { ...live, used_slots: NaN }]) {
    const html = renderToStaticMarkup(<DesktopOverview snapshot={snapshot} />);
    expect(html).toContain("opsDesktopUnavailable");
    expect(html).not.toContain("<dd");
  }
  const idle = { online_devices: 0, active_sessions: 0, watch_sessions: 0, used_slots: 0, slot_limit: 96 };
  expect(renderToStaticMarkup(<DesktopOverview snapshot={idle} />)).toContain("0 / 96");
});
