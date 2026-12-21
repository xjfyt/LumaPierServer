import { inspections } from "../lib/fleetViews";

const links: Record<string, string[]> = {
  peers: ["id", "online", "group_id", "inspection", "owner_id"],
  users: ["group_id"],
  active_connection: ["peer_id"],
  audit_conn: ["peer_id", "from_peer", "from", "to"],
  audit_file: ["peer_id", "from_peer"],
  audit_alarm: ["device", "conn_id", "from", "to"],
  login_log: ["user_id", "from", "to"],
  deployment_events: ["token_id"],
  strategy_assignments: ["target_type", "target_id"],
};

export function validDeploymentTokenId(value: string) {
  return /^\d{1,10}$/.test(value) && Number(value) <= 2147483647;
}

// Accept exact matching only alongside a device field exposed by this resource.
export function linkedFilters(resource: string, params: URLSearchParams, allowOwner = false) {
  const filters: Record<string, string> = {};
  for (const name of links[resource] ?? []) {
    const value = params.get(name);
    if (!value) continue;
    // Keep malformed owner IDs visible in the admin input. ResourcePage blocks
    // requests until corrected so a bad link cannot select every account.
    if (name === "owner_id" && !allowOwner) continue;
    if (name === "token_id" && !validDeploymentTokenId(value)) continue;
    if (["user_id", "group_id", "conn_id"].includes(name) && !/^\d+$/.test(value)) continue;
    if (name === "online" && value !== "true" && value !== "false") continue;
    if (name === "inspection" && !inspections.some((option) => option.value === value)) continue;
    if (name === "from" || name === "to") {
      const date = new Date(value);
      if (!Number.isFinite(date.valueOf()) || date.toISOString().slice(0, 10) !== value) continue;
    }
    filters[name] = value;
    if (resource === "peers" && name === "id") filters.exact_id = "true";
    if (["peer_id", "from_peer", "device"].includes(name) && params.get(`exact_${name}`) === "true") {
      filters[`exact_${name}`] = "true";
    }
  }
  return filters;
}

export function editFilter(filters: Record<string, string>, name: string, value: string) {
  const next = { ...filters };
  delete next[`exact_${name}`];
  if (value) next[name] = value;
  else delete next[name];
  return next;
}
