import { expect, it } from "vitest";
import { ruleChanges, setRule, type ConnectionRules } from "./connectionRules";

const initial: ConnectionRules = {
  allowed_incomings: [{ type: 2, name: "Alex" }],
  allowed_outgoings: [{ type: 1, name: "Lab" }],
};

it("sends only the edited direction, keeping a user and a group with identical names distinct", () => {
  const changed = setRule(initial, "allowed_incomings", { type: 0, name: "Alex" }, true);
  expect(ruleChanges(initial, changed, 0)).toEqual({
    allowed_incomings: [{ type: 2, name: "Alex" }, { type: 0, name: "Alex" }],
  });
  const undone = setRule(changed, "allowed_incomings", { type: 0, name: "Alex" }, false);
  expect(ruleChanges(initial, undone, 0)).toEqual({});
});

it("synchronizes self-access in a user group's incoming and outgoing rules", () => {
  const group = { type: 0, name: "Team" } as const;
  const draft = setRule(initial, "allowed_outgoings", group, true, "Team");
  expect(ruleChanges(initial, draft, 0)).toEqual({
    allowed_incomings: [...initial.allowed_incomings, group],
    allowed_outgoings: [...initial.allowed_outgoings, group],
  });
  expect(setRule(draft, "allowed_incomings", group, false, "Team")).toEqual(initial);
});

it("can explicitly clear a device group's incoming list without sending an outgoing field", () => {
  expect(ruleChanges(initial, { allowed_incomings: [], allowed_outgoings: [] }, 1))
    .toEqual({ allowed_incomings: [] });
});
