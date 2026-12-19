import { expect, it } from "vitest";
import { deviceWatchKey, deviceWatchParams, parseDeviceWatch } from "./deviceWatch";

it("keeps each account's watch separate and skips empty watches", () => {
  expect(deviceWatchKey("team-a")).not.toEqual(deviceWatchKey("team-b"));
  expect(deviceWatchKey("")).toBeNull();
  expect(deviceWatchParams(parseDeviceWatch(null))).toBeNull();
  expect(deviceWatchParams(parseDeviceWatch("{"))).toBeNull();
  expect(deviceWatchParams(parseDeviceWatch('{"row_id":14}'))).toBeNull();
});

it("fetches IDs from different pages in one bounded request", () => {
  const ids = parseDeviceWatch('[7,102,7,0,-2,null,2.5,"13",2147483648,51]');
  expect(deviceWatchParams(ids)).toEqual({ row_ids: "7,102,51", page: 1, page_size: 100 });
  const many = Array.from({ length: 105 }, (_, index) => index + 1);
  expect(parseDeviceWatch(JSON.stringify(many))).toEqual(many.slice(0, 100));
});
