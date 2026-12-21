import { expect, it } from "vitest";
import { admissionQuery, admissionStatusMatches } from "./admissionFilters";

it.each(["", "status=", "status=unknown", "status=constructor"])(
  "keeps unfiltered and unrecognised routes compatible with existing servers (%s)", (query) => {
    const params = admissionQuery(new URLSearchParams(query), "", 1);
    expect(params).toEqual({ device_id: "", page: 1, page_size: 20 });
    expect(params).not.toHaveProperty("status");
    expect(admissionStatusMatches(params.status, { list: [{ status: "revoked" }] })).toBe(true);
  },
);

it.each(["pending", "approved", "revoked"] as const)(
  "forwards %s to the server together with device search and pagination", (status) => {
    const params = new URLSearchParams({ status });
    const result = admissionQuery(params, "104", 3);
    expect(result).toEqual({ status, device_id: "104", page: 3, page_size: 20 });
    expect(admissionStatusMatches(result.status, { status, list: [{ status }] })).toBe(true);
    expect(admissionStatusMatches(result.status, { status, list: [] })).toBe(true);
    params.delete("status");
    expect(admissionQuery(params, "104", 1)).not.toHaveProperty("status");
  },
);

it("does not offer reviews for an unconfirmed or mixed pending page", () => {
  expect(admissionStatusMatches("pending", { list: [{ status: "pending" }] })).toBe(false);
  expect(admissionStatusMatches("pending", { status: "revoked", list: [] })).toBe(false);
  expect(admissionStatusMatches("pending", { status: "pending", list: [{ status: "approved" }] })).toBe(false);
});
