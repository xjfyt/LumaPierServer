export type RuleSubject = 0 | 1 | 2;
export type RuleType = 0 | 1 | 2;
export type RuleDirection = "allowed_incomings" | "allowed_outgoings";

export interface Rule {
  type: RuleType;
  name: string;
}

export interface ConnectionRules {
  allowed_incomings: Rule[];
  allowed_outgoings: Rule[];
}

export function hasRule(rules: Rule[], entry: Rule): boolean {
  return rules.some((rule) => rule.type === entry.type && rule.name === entry.name);
}

function updated(rules: Rule[], entry: Rule, add: boolean): Rule[] {
  if (hasRule(rules, entry) === add) return rules;
  return add ? [...rules, entry] : rules.filter((rule) => rule.type !== entry.type || rule.name !== entry.name);
}

export function setRule(rules: ConnectionRules, direction: RuleDirection, entry: Rule, add: boolean, self?: string) {
  // The two views of a user group's permission to connect to itself represent a single grant.
  if (entry.type === 0 && self === entry.name) {
    return {
      allowed_incomings: updated(rules.allowed_incomings, entry, add),
      allowed_outgoings: updated(rules.allowed_outgoings, entry, add),
    };
  }
  return { ...rules, [direction]: updated(rules[direction], entry, add) };
}

export function ruleChanges(original: ConnectionRules, draft: ConnectionRules, kind: RuleSubject) {
  const changes: Partial<ConnectionRules> = {};
  const directions: RuleDirection[] = kind === 0 ? ["allowed_incomings", "allowed_outgoings"]
    : kind === 1 ? ["allowed_incomings"] : ["allowed_outgoings"];
  for (const key of directions) {
    const before = original[key];
    const after = draft[key];
    if (before.length !== after.length || after.some((entry) => !hasRule(before, entry))) changes[key] = after;
  }
  return changes;
}

export function ruleReview(original: ConnectionRules, changes: Partial<ConnectionRules>) {
  return (Object.keys(changes) as RuleDirection[]).map((direction) => {
    const before = original[direction];
    const after = changes[direction] ?? [];
    return {
      direction,
      added: after.filter((rule) => !hasRule(before, rule)),
      removed: before.filter((rule) => !hasRule(after, rule)),
    };
  });
}
