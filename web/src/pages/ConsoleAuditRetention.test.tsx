import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { BatchSummary, hasCleanupCandidates } from "./ConsoleAuditRetention";

vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));
vi.mock("../lib/api", () => ({}));

const empty = { cutoff: null, console: 0, login: 0, connection: 0, file: 0, alarm: 0 };
const dateFormat = new Intl.DateTimeFormat("en");

it("allows a receipts-only cleanup and displays the preview count", () => {
  const batch = { ...empty, receipts: 37 };
  expect(hasCleanupCandidates(batch)).toBe(true);
  const html = renderToStaticMarkup(<BatchSummary batch={batch} dateFormat={dateFormat} removed={false} />);
  expect(html).toContain("auditReceipts");
  expect(html).toContain(">37<");
});

it("does not invent a receipt count for runs from an older server", () => {
  expect(hasCleanupCandidates(empty)).toBe(false);
  expect(hasCleanupCandidates({ ...empty, file: 1 })).toBe(true);
  const html = renderToStaticMarkup(<BatchSummary batch={empty} dateFormat={dateFormat} removed />);
  expect(html).not.toContain("auditReceipts");
});
