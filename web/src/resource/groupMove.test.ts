import { expect, it } from "vitest";
import { groupMember, groupMovePayload } from "./groupMove";

it("requires explicit eligibility and excludes protected or malformed entries", () => {
  const account = { id: 3, username: "example", group_id: 4 };
  expect(groupMember("users", account)).toBeNull();
  expect(groupMember("users", { ...account, can_batch_group: false })).toBeNull();
  expect(groupMember("users", { ...account, can_batch_group: true, is_admin: true })).toBeNull();
  expect(groupMember("users", { ...account, can_batch_group: true })?.id).toBe(3);
  expect(groupMember("peers", { row_id: Number.MAX_SAFE_INTEGER + 1, group_id: 1 })).toBeNull();
});

it("submits local row IDs and original group IDs, treating unassigned as an explicit destination", () => {
  const rows = [
    groupMember("peers", { id: "12345", row_id: 11, group_id: 0 })!,
    groupMember("peers", { id: "12346", row_id: 12, group_id: 7 })!,
  ];
  expect(groupMovePayload(rows, "0")).toEqual({
    group_id: 0, members: [{ id: 11, group_id: 0 }, { id: 12, group_id: 7 }],
  });
  for (const value of ["", "-1", "1.3", String(Number.MAX_SAFE_INTEGER + 1)]) {
    expect(groupMovePayload(rows, value)).toBeNull();
  }
  expect(groupMovePayload(rows.slice(0, 1), "0")).toBeNull();
});
