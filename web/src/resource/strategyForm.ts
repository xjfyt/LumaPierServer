type Form = Record<string, unknown>;

// Null denotes an unreadable map. An empty map explicitly clears a strategy.
export function parseStrategyOptionsValue(value: unknown): Record<string, string> | null {
  let entries: [string, unknown][];
  if (typeof value === "string") {
    const raw = value.trim();
    if (!raw) return {};
    if (raw.startsWith("{") || raw.startsWith("[")) {
      try {
        value = JSON.parse(raw);
      } catch {
        return null;
      }
    }
  }
  if (typeof value === "string") {
    entries = [];
    for (const pair of value.split(",")) {
      const separator = pair.indexOf("=");
      if (separator < 0) return null;
      entries.push([pair.slice(0, separator), pair.slice(separator + 1)]);
    }
  } else if (value && typeof value === "object" && !Array.isArray(value)) {
    entries = Object.entries(value);
  } else {
    return null;
  }
  const options = new Map<string, string>();
  for (const [name, raw] of entries) {
    const key = name.trim();
    if (!key || options.has(key)) return null;
    if (typeof raw === "boolean") options.set(key, raw ? "Y" : "N");
    else if (typeof raw === "string") options.set(key, raw.trim());
    else if (typeof raw === "number" && Number.isFinite(raw)) options.set(key, String(raw));
    else return null;
  }
  return Object.fromEntries(options);
}

export function strategyChanges(original: Form, form: Form): Form {
  const changes: Form = {};
  for (const key of ["name", "note", "status", "config_options", "extra"]) {
    if (!Object.hasOwn(form, key) || form[key] === original[key]) continue;
    if (key === "config_options" || key === "extra") {
      const before = parseStrategyOptionsValue(original[key]);
      const after = parseStrategyOptionsValue(form[key]);
      if (before && after && Object.keys(before).length === Object.keys(after).length &&
        Object.keys(before).every((name) => before[name] === after[name])) continue;
    }
    changes[key] = form[key];
  }
  return changes;
}
