import { expect, it } from "vitest";
import { editFilter, linkedFilters } from "./linkedFilters";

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
  expect(linkedFilters("audit_alarm", params)).toEqual({ to: "2026-03-01" });
  expect(linkedFilters("audit_alarm", new URLSearchParams("from=2026-01-01&to=2026-01-31")))
    .toEqual({ from: "2026-01-01", to: "2026-01-31" });
});

it("exposes owner filters only for the administrator's device list", () => {
  for (const owner_id of ["0", "123", "-1"]) {
    const params = new URLSearchParams({ owner_id });
    expect(linkedFilters("peers", params, true)).toEqual({ owner_id });
    expect(linkedFilters("peers", params)).toEqual({});
    expect(linkedFilters("my_peer", params, true)).toEqual({});
  }
});

it("preserves the existing device and strategy links", () => {
  const params = new URLSearchParams("id=100&target_type=user&target_id=42");
  expect(linkedFilters("address_book", params)).toEqual({});
  const peers = linkedFilters("peers", params);
  expect(peers).toEqual({ id: "100", exact_id: "true" });
  expect(editFilter(peers, "id", "100")).toEqual({ id: "100" });
  expect(linkedFilters("strategy_assignments", params)).toEqual({ target_type: "user", target_id: "42" });
});

it("accepts only supported inspection links in the administrative device directory", () => {
  for (const inspection of ["offline", "unreported", "stale", "disabled", "ungrouped"]) {
    const params = new URLSearchParams({ inspection, online: "false", view: "watch", row_ids: "2" });
    expect(linkedFilters("peers", params)).toEqual({ inspection, online: "false" });
    for (const other of ["my_peer", "accessible_peer", "audit_conn"]) {
      expect(linkedFilters(other, params)).toEqual({});
    }
  }
  expect(linkedFilters("peers", new URLSearchParams("inspection=invalid&exact_id=true"))).toEqual({});
});

it("preserves exact drawer filters for lists and exports until the linked field is edited", () => {
  const params = new URLSearchParams("peer_id=Lab%2B1&exact_peer_id=true&from_peer=East&exact_from_peer=true");
  const peer = { peer_id: "Lab+1", exact_peer_id: "true" };
  expect(linkedFilters("active_connection", params)).toEqual(peer);
  for (const resource of ["audit_conn", "audit_file"]) {
    const filters = linkedFilters(resource, params);
    expect(filters).toEqual({ ...peer, from_peer: "East", exact_from_peer: "true" });
    expect(editFilter(filters, "from_peer", "E")).toEqual({ ...peer, from_peer: "E" });
    expect(editFilter(filters, "from_peer", "")).toEqual(peer);
    expect(editFilter(filters, "from", "2026-10-01")).toEqual({ ...filters, from: "2026-10-01" });
  }
  const alarm = linkedFilters("audit_alarm", new URLSearchParams("device=Lab&exact_device=true"));
  expect(alarm).toEqual({ device: "Lab", exact_device: "true" });
  expect(editFilter(alarm, "device", "Lab")).toEqual({ device: "Lab" });
  expect(linkedFilters("audit_conn", new URLSearchParams("exact_peer_id=true&from_peer=E&exact_from_peer=1")))
    .toEqual({ from_peer: "E" });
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
