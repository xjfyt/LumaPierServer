export type Assignment =
  | { role: "member" | "audit_reader" }
  | { role: "device_group_operator"; group_ids: number[] }
  | { role: "scoped_administrator"; group_ids: number[]; collection_ids: number[] };

export type CombinedAssignment = {
  role: "combined";
  audit: boolean;
  user_group_ids: number[];
  device_group_ids: number[];
};

export function assignmentForSave(current?: Assignment | CombinedAssignment, draft?: Assignment): Assignment | undefined {
  if (!current || current.role === "combined" || !draft) return;
  if ("group_ids" in draft && !draft.group_ids.length) return;
  if (draft.role !== "scoped_administrator") return draft;

  // Hidden assignments must follow the last server response, never a stale form.
  return {
    role: draft.role,
    group_ids: draft.group_ids,
    collection_ids: current.role === "scoped_administrator" ? current.collection_ids : [],
  };
}
