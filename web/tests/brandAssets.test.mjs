import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const read = (path) => readFileSync(new URL(path, import.meta.url));
const asset = (name) => read("../../resources/web/" + name);
const normalized = (bytes) => bytes.toString("utf8").replaceAll("\r\n", "\n");

describe("LumaPier built-in icons", () => {
  it("uses the same vector for the console and viewer", () => {
    expect(normalized(asset("favicon.svg"))).toBe(normalized(read("../public/lumapier.svg")));
  });

  it("keeps the installed app icons and offline cache in sync", () => {
    const manifest = JSON.parse(asset("manifest.json").toString("utf8"));
    const worker = normalized(asset("flutter_service_worker.js"));
    const entries = JSON.parse(/const RESOURCES = (\{[^;]+\});/.exec(worker)[1]);
    const check = (name, bytes) => {
      // This Flutter manifest uses content fingerprints for cache invalidation.
      expect(entries[name], name).toBe(createHash("md5").update(bytes).digest("hex"));
    };
    check("favicon.svg", normalized(asset("favicon.svg")));
    expect(manifest.icons).toHaveLength(4);
    for (const icon of manifest.icons) {
      const png = asset(icon.src);
      expect(png.toString("ascii", 1, 4)).toBe("PNG");
      expect(icon.sizes).toBe(`${png.readUInt32BE(16)}x${png.readUInt32BE(20)}`);
      check(icon.src, png);
    }
  });
});
