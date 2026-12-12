import { expect, it } from "vitest";
import { parseStrategyOptionsValue, strategyChanges } from "./strategyForm";

it("reads flat JSON or compact strategy settings and preserves equals signs in values", () => {
  expect(parseStrategyOptionsValue('{" enabled ":true,"count":3,"quiet":false}'))
    .toEqual({ enabled: "Y", count: "3", quiet: "N" });
  expect(parseStrategyOptionsValue(" device = a=b , mode= ")).toEqual({ device: "a=b", mode: "" });
  expect(parseStrategyOptionsValue("")).toEqual({});
});

it("distinguishes invalid data from an explicit clear", () => {
  for (const value of ['{"partial":', "true", "5", "[]", "a=yes,b", "a=1, a=2", { k: null }, { k: {} }, { " ": 3 }]) {
    expect(parseStrategyOptionsValue(value)).toBeNull();
  }
  const saved = { name: "Team", note: "Old", status: 2, config_options: "{bad", extra: '{"old":1}' };
  expect(strategyChanges(saved, { note: "Changed" })).toEqual({ note: "Changed" });
  expect(strategyChanges(saved, { ...saved, note: "" })).toEqual({ note: "" });
  expect(strategyChanges(saved, { ...saved, extra: "{}" })).toEqual({ extra: "{}" });
});

it("omits reverted controls and sends only explicitly changed strategy fields", () => {
  const saved = { id: 7, name: "Lab", status: 2, config_options: '{"enable-audio":"Y"}' };
  expect(strategyChanges(saved, { ...saved, config_options: { "enable-audio": "Y" } })).toEqual({});
  expect(strategyChanges(saved, { ...saved, status: 1, config_options: {} })).toEqual({ status: 1, config_options: {} });
});
