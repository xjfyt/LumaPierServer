import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { StrategyDelivery } from "./StrategyDelivery";

vi.mock("react-i18next", () => ({ useTranslation: () => ({ t: (key: string) => key }) }));

it("keeps missing and pending delivery distinct without inventing a change time", () => {
  expect(renderToStaticMarkup(<StrategyDelivery />)).toContain("strategyDeliveryUnknown");
  const waiting = renderToStaticMarkup(<StrategyDelivery delivery={{ state: "waiting", changed_at: null }} />);
  expect(waiting).toContain("strategyWaiting");
  expect(waiting).not.toContain("strategyDeliveryChanged");
});

it("distinguishes an offered policy from a matching revision report and explains the limit", () => {
  const changed_at = "2026-11-28 18:30:00";
  const offered = renderToStaticMarkup(<StrategyDelivery delivery={{ state: "offered", changed_at }} />);
  expect(offered).toContain("strategyOffered");
  expect(offered).not.toContain("strategyReported");
  const reported = renderToStaticMarkup(
    <StrategyDelivery timeZone="Asia/Shanghai" delivery={{ state: "reported", changed_at }} />,
  );
  expect(reported).toContain("strategyReportedHint");
  expect(reported).toContain("2026-11-29 02:30:00");
});
