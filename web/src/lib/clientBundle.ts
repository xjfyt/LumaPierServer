export interface ClientProfile {
  host: string;
  relay: string;
  api: string;
  key: string;
}

export interface ClientBundleStatus {
  available: boolean;
  reason: "missing" | "invalid" | "unconfigured" | "busy" | null;
  platform: string;
  filename: string;
  source_sha256: string | null;
  source_size_bytes: number | null;
  profile: ClientProfile | null;
}

export const bundleName = "LumaPier-Windows-x64.zip";
const hashPattern = /^[a-f0-9]{64}$/i;

export function profileText(profile?: ClientProfile | null) {
  if (!profile?.host?.trim() || !profile.key?.trim()) return "";
  const { host, relay, api, key } = profile;
  return JSON.stringify({ host, relay, api, key }, null, 2) + "\n";
}

export function bundleReady(status?: ClientBundleStatus) {
  return Boolean(status?.available && !status.reason && status.platform === "windows-x64" &&
    status.filename === bundleName && hashPattern.test(status.source_sha256 ?? "") &&
    Number(status.source_size_bytes) > 0 && profileText(status.profile));
}

export async function verifyBundle(bytes: ArrayBuffer, checksum: string) {
  const magic = new Uint8Array(bytes, 0, Math.min(4, bytes.byteLength));
  if (!hashPattern.test(checksum) || magic[0] !== 80 || magic[1] !== 75 || magic[2] !== 3 || magic[3] !== 4) {
    return "invalid";
  }
  if (!globalThis.crypto?.subtle) return "manual";
  const hash = await crypto.subtle.digest("SHA-256", bytes);
  const actual = Array.from(new Uint8Array(hash), (b) => b.toString(16).padStart(2, "0")).join("");
  return actual === checksum.toLowerCase() ? "verified" : "invalid";
}
