import { expect, it } from "vitest";
import { assignmentForSave } from "./consoleAssignment";

const scoped = { role: "scoped_administrator" as const, group_ids: [4], collection_ids: [7] };

it("preserves only server-assigned legacy scopes when editing user groups", () => {
  const draft = { ...scoped, group_ids: [5], collection_ids: [8] };
  expect(assignmentForSave(scoped, draft)).toEqual({ ...scoped, group_ids: [5] });
  expect(assignmentForSave({ role: "member" }, draft)).toEqual({ ...draft, collection_ids: [] });
});

it("does not allow hidden scopes to satisfy the visible group requirement", () => {
  expect(assignmentForSave(scoped, { ...scoped, group_ids: [] })).toBeUndefined();
  expect(assignmentForSave(scoped, { role: "device_group_operator", group_ids: [] })).toBeUndefined();
});

it("keeps combined roles read-only and waits for the server assignment", () => {
  const combined = { role: "combined" as const, audit: true, user_group_ids: [4], device_group_ids: [] };
  expect(assignmentForSave(combined, scoped)).toBeUndefined();
  expect(assignmentForSave(undefined, scoped)).toBeUndefined();
});
