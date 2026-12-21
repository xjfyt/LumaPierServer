import { expect, it } from "vitest";
import { auditDevice } from "./auditDevice";

it("retains historical labels without turning them into fleet links", () => {
  const legacy = { target: "address_book", name: " Former PC ", note: "office" };
  expect(auditDevice("123", legacy, true, "device"))
    .toEqual({ primary: "Former PC", note: "office", canLink: false });
  expect(auditDevice("123", { target: "unknown" }, true, "device").canLink).toBe(false);
});

it("links only authorized devices and explicit device fallbacks", () => {
  const peer = { target: "device", name: "PC", note: "office" };
  expect(auditDevice("123", peer, false, "device"))
    .toEqual({ primary: "123", note: "", canLink: false });
  expect(auditDevice("123", peer, true).canLink).toBe(true);
  expect(auditDevice("123", undefined, true).canLink).toBe(false);
  expect(auditDevice("123", null, true, "device").canLink).toBe(true);
});
