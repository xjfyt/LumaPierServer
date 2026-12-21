import { apiGet, apiPost } from "./api";

const path = "/api/device-preferences";
const importPath = path + "/import";
type Preference = { alias: string; favorite: boolean; version: number };
export type DevicePreference = Preference & { id: string };

function count(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}

export function ownedPreference(row: Record<string, unknown>): DevicePreference | null {
  const p = row.preference as Partial<Preference> | undefined;
  if (row.status !== 1 || typeof row.id !== "string" || !row.id.trim()
    || !p || !count(p.version) || typeof p.favorite !== "boolean" || typeof p.alias !== "string") return null;
  return { id: row.id, alias: p.alias, favorite: p.favorite, version: p.version };
}

export async function savePreference(base: DevicePreference, alias: string, favorite: boolean) {
  const result = await apiPost<DevicePreference>(path, {
    id: base.id, expected_version: base.version, alias: alias.trim(), favorite,
  });
  if (result?.id !== base.id || result.version !== base.version + 1 || result.favorite !== favorite) {
    throw new Error("Unexpected preference response");
  }
}

type ImportReport = {
  preview: boolean;
  total: number;
  merged: number;
  eligible: number;
  inserted: number;
};

function report(result: ImportReport, preview: boolean) {
  if (result?.preview !== preview || !count(result.total) || !count(result.merged)
    || !count(result.eligible) || !count(result.inserted)
    || result.total < result.merged + result.eligible
    || result.inserted !== (preview ? 0 : result.eligible)) {
    throw new Error("Unexpected import response");
  }
  return { ...result, skipped: result.total - result.merged - result.eligible };
}

export async function previewImport() {
  return report(await apiGet<ImportReport>(importPath), true);
}

export async function confirmImport() {
  return report(await apiPost<ImportReport>(importPath, { confirm: true }), false);
}
