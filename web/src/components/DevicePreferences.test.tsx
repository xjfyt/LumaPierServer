import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, expect, it, vi } from "vitest";
import { apiGet, apiPost } from "../lib/api";
import { confirmImport, ownedPreference, previewImport, savePreference } from "../lib/devicePreferences";
import { preferenceMessages } from "../locales/devicePreferences";
import { DevicePreferenceButton, PreferenceImportButton } from "./DevicePreferences";

vi.mock("../lib/api", () => ({ apiGet: vi.fn(), apiPost: vi.fn() }));
vi.mock("react-i18next", () => ({ useTranslation: () => ({ t: (key: string) => key }) }));

const row = { id: "Desk-4", status: 1, preference: { favorite: true, alias: "Desk", version: 3 } };
const report = { preview: true, total: 9, merged: 2, eligible: 4, inserted: 0 };
beforeEach(() => { vi.resetAllMocks(); });

it("shows favorites and import without sending a request until the user acts", () => {
  const html = renderToStaticMarkup(
    <QueryClientProvider client={new QueryClient()}>
      <DevicePreferenceButton row={row} />
      <PreferenceImportButton />
    </QueryClientProvider>,
  );
  expect(html).toContain("personalDevice · Desk-4");
  expect(html).toContain("favoriteDevice");
  expect(html).toContain("preferenceImport");
  expect(html).not.toContain("preferenceConfirm");
  expect(apiGet).not.toHaveBeenCalled();
  expect(apiPost).not.toHaveBeenCalled();
});

it.each([
  { status: 2 }, { preference: undefined }, { id: "" }, { preference: { ...row.preference, version: -1 } },
])("omits disabled and incomplete rows %j", (patch) => {
  expect(renderToStaticMarkup(<DevicePreferenceButton row={{ ...row, ...patch }} />)).toBe("");
});

it("passes only explicit metadata and the version displayed at edit time", async () => {
  const original = ownedPreference({ ...row, note: "unused", user_id: 43 })!;
  vi.mocked(apiPost).mockResolvedValue({ id: row.id, favorite: false, alias: "Studio", version: 4 });
  await savePreference(original, " Studio ", false);
  expect(apiPost).toHaveBeenCalledWith("/api/device-preferences", {
    id: "Desk-4", alias: "Studio", favorite: false, expected_version: 3,
  });
  vi.mocked(apiPost).mockResolvedValue({ id: "Other", favorite: false, version: 4 });
  await expect(savePreference(original, "Studio", false)).rejects.toThrow();
});

it("separates the read-only preview and explicit confirmation and recounts inserts", async () => {
  vi.mocked(apiGet).mockResolvedValue(report);
  expect(await previewImport()).toEqual({ ...report, skipped: 3 });
  expect(apiGet).toHaveBeenCalledWith("/api/device-preferences/import");
  expect(apiPost).not.toHaveBeenCalled();
  vi.mocked(apiPost).mockResolvedValue({ ...report, preview: false, eligible: 3, inserted: 3 });
  expect(await confirmImport()).toMatchObject({ inserted: 3, skipped: 4 });
  expect(apiPost).toHaveBeenCalledWith("/api/device-preferences/import", { confirm: true });
});

it.each([{ preview: false }, { eligible: 10 }, { inserted: 1 }, { total: -1 }])(
  "blocks confirmation on malformed preview %j", async (patch) => {
    vi.mocked(apiGet).mockResolvedValue({ ...report, ...patch });
    await expect(previewImport()).rejects.toThrow();
    expect(apiPost).not.toHaveBeenCalled();
  },
);

it("keeps all language keys in sync", () => {
  for (const messages of Object.values(preferenceMessages)) {
    expect(Object.keys(messages).sort()).toEqual(Object.keys(preferenceMessages.en).sort());
  }
});
