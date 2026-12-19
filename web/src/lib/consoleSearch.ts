import { normalizeId } from "../connect/client";

type Page = { key: string; to: string };
export type SearchSection = { key: string; items: Page[] };

// Keep secondary settings out of the initial menu. Only expose them through
// their visible parent, never from a global list of unfiltered routes.
function expand(item: Page, query: string) {
  if (item.to === "/peers") return [
    item,
    { key: "deviceWall", to: "/peers?view=wall" },
    { key: "deviceWatchWall", to: "/peers?view=watch" },
  ];
  if (query && item.to === "/settings") return [
    item,
    { key: "settingsTabLoginSecurity", to: "/settings?tab=security" },
    { key: "settingsTabEmail", to: "/settings?tab=email" },
    { key: "ldapSettingsTab", to: "/settings?tab=ldap" },
    { key: "databaseBackups", to: "/settings?tab=backups" },
  ];
  if (query && item.to === "/my") return [
    item,
    { key: "accountSecurity", to: "/my#account-security" },
    { key: "loginMethods", to: "/my#login-methods" },
  ];
  return [item];
}

function fold(value: string) {
  return value.normalize("NFKC").toLowerCase().replace(/ё/g, "е");
}

function fuzzyMatch(title: string, term: string) {
  let from = 0;
  for (const char of term) {
    const index = title.indexOf(char, from);
    if (index === -1) return false;
    from = index + char.length;
  }
  return true;
}

export function searchConsole(sections: SearchSection[], input: string, label: (key: string) => string) {
  const query = input.trim();
  const normalized = fold(query);
  const terms = normalized.split(/\s+/);
  const groups = sections.map(({ key, items }) => {
    const group = label(key);
    const entries = items.flatMap((item) => expand(item, query));
    const hits = entries.flatMap((item) => {
      const title = label(item.key);
      const name = fold(title);
      const relay = item.to === "/serverCmd" ? [label("relayPool"), label("relayServer"), "hbbs hbbr"] : [];
      const keywords = fold([group, title, item.key, item.to.split(/[?#]/)[0], ...relay].join(" "));
      const rank = !query || name === normalized ? 0
        : name.startsWith(normalized) ? 1
        : name.includes(normalized) ? 2
        : terms.every((term) => keywords.includes(term)) ? 3
        : terms.every((term) => fuzzyMatch(name, term)) ? 4 : -1;
      return rank < 0 ? [] : [{ ...item, group, title, rank, id: "" }];
    });
    return hits.sort((a, b) => a.rank - b.rank);
  });
  const hits = groups.filter((group) => group.length)
    .sort((a, b) => a[0].rank - b[0].rank).flat();

  // Ordinary words should never become URL parameters just by pressing Enter.
  // ResourcePage treats /peers?id=… as an exact match and checks group access.
  if (sections.some(({ items }) => items.some(({ to }) => to === "/peers"))) {
    const id = normalizeId(query.startsWith("#") ? query.slice(1) : /\d/.test(query) ? query : "");
    if (id) hits.unshift({
      key: "deviceId", group: label("devices"), title: label("consoleSearchDevice"),
      to: `/peers?${new URLSearchParams({ id })}`, id, rank: 0,
    });
  }
  return hits;
}
