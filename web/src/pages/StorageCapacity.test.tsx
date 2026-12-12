import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { StorageCapacity, type Capacity } from "./StorageCapacity";

vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: "en" } }),
}));

it("reports the lowest available volume without adding shared free space", () => {
  const first = { kind: "api", available_bytes: 1024 ** 3, total_bytes: 1024 ** 4, status: "ok" } as const;
  const report: Capacity = { threshold_mib: 512, database_bytes: 1024 ** 2,
    volumes: [first, { ...first, kind: "uploads" }] };
  const html = renderToStaticMarkup(<StorageCapacity capacity={report} />);
  expect(html).toContain("1 MiB");
  expect(html).toContain("1 GiB");
  expect(html).not.toContain("2 GiB");
});

it("distinguishes a full disk from a measurement failure and expands the affected rows", () => {
  const show = (volume: Capacity["volumes"][number]) => renderToStaticMarkup(
    <StorageCapacity capacity={{ database_bytes: null, threshold_mib: 1024, volumes: [volume] }} />,
  );
  const full = show({ kind: "signal", available_bytes: 0, total_bytes: 1024, status: "low" });
  expect(full).toContain("0 B");
  expect(full).toContain("capacityLowLabel");
  expect(full).toContain("<details open");
  const missing = show({ kind: "api", available_bytes: null, total_bytes: null, status: "unknown" });
  expect(missing).toContain("capacity_unknown");
  expect(missing).not.toContain("0 B");
});
