import { expect, it } from "vitest";
import { bundleName, bundleReady, profileText, verifyBundle, type ClientBundleStatus } from "./clientBundle";

const profile = { host: "id.example.test", relay: "relay.example.test", api: "https://api.example.test", key: "public" };
const status: ClientBundleStatus = {
  available: true, reason: null, filename: bundleName, platform: "windows-x64",
  source_size_bytes: 128, source_sha256: "a".repeat(64), profile,
};

it("exports only the four public profile fields even when the package is missing", () => {
  const data = { ...profile, extra: "unused" };
  expect(JSON.parse(profileText(data))).toEqual(profile);
  expect(profileText(null)).toBe("");
  expect(profileText({ ...profile, host: " " })).toBe("");
  expect(bundleReady(status)).toBe(true);
  expect(bundleReady({ ...status, reason: "missing", available: false })).toBe(false);
  expect(bundleReady({ ...status, source_sha256: null })).toBe(false);
  expect(bundleReady({ ...status, profile: null })).toBe(false);
});

it("verifies the configured archive against its own digest and rejects invalid bytes", async () => {
  const bytes = new Uint8Array([80, 75, 3, 4, 42]).buffer;
  const hash = await crypto.subtle.digest("SHA-256", bytes);
  const digest = Array.from(new Uint8Array(hash), n => n.toString(16).padStart(2, "0")).join("");
  expect(await verifyBundle(bytes, digest)).toBe("verified");
  expect(await verifyBundle(bytes, status.source_sha256!)).toBe("invalid");
  expect(await verifyBundle(new ArrayBuffer(0), digest)).toBe("invalid");
});
