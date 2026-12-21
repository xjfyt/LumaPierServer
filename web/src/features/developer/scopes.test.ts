import { expect, it } from "vitest";
import { availableScopes, isConsoleOperation } from "./scopes";

it("offers only active scopes for the current role when connected to legacy servers", () => {
  const scopes = ["devices:read", "users:write", "address-books:read", "address-books:write"]
    .map((id) => ({ id, label: id, admin_only: id === "users:write" }));
  expect(availableScopes(scopes, false)).toEqual([scopes[0]]);
  expect(availableScopes(scopes, true)).toEqual(scopes.slice(0, 2));
});

it("hides retired operations in both relative and versioned API specs", () => {
  expect(isConsoleOperation("/address-books")).toBe(false);
  expect(isConsoleOperation("/api/v1/address-books/{id}")).toBe(false);
  expect(isConsoleOperation("/api/v1/devices/{id}")).toBe(true);
});
