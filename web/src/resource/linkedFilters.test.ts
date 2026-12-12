import { expect, it } from "vitest";
import { linkedFilters } from "./linkedFilters";

it("opens the requested group, including group zero, without accepting hidden list parameters", () => {
  const params = new URLSearchParams("group_id=0&online=false&view=wall&page_size=10000&exact_id=true&admin=true");
  expect(linkedFilters("peers", params)).toEqual({ group_id: "0", online: "false" });
  expect(linkedFilters("users", params)).toEqual({ group_id: "0" });
  expect(linkedFilters("accessible_peer", params)).toEqual({});
  expect(linkedFilters("peers", new URLSearchParams("group_id=NaN&online=1"))).toEqual({});
});

it("links to the right side of each audit and ignores invalid dates", () => {
  const params = new URLSearchParams("peer_id=Lab%2B1&from_peer=East&user_id=41&from=2026-02-30&to=2026-03-01");
  expect(linkedFilters("audit_conn", params)).toEqual({ peer_id: "Lab+1", from_peer: "East", to: "2026-03-01" });
  expect(linkedFilters("active_connection", params)).toEqual({ peer_id: "Lab+1" });
  expect(linkedFilters("login_log", params)).toEqual({ user_id: "41", to: "2026-03-01" });
  expect(linkedFilters("audit_alarm", params)).toEqual({});
});

it("preserves the existing device and strategy links", () => {
  const params = new URLSearchParams("id=100&target_type=user&target_id=42");
  expect(linkedFilters("address_book", params)).toEqual({ id: "100" });
  expect(linkedFilters("peers", params)).toEqual({ id: "100" });
  expect(linkedFilters("strategy_assignments", params)).toEqual({ target_type: "user", target_id: "42" });
});

it("links deployment history by numeric token ID alone, including the unassociated filter", () => {
  for (const id of ["0", "254"]) {
    expect(linkedFilters("deployment_events", new URLSearchParams(`token_id=${id}&token=test&result=OK`)))
      .toEqual({ token_id: id });
  }
  for (const id of ["-1", "1.5", "2147483648", "not-an-id"]) {
    expect(linkedFilters("deployment_events", new URLSearchParams({ token_id: id }))).toEqual({});
  }
});
