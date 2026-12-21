export interface Scope {
  id: string;
  label: string;
  admin_only: boolean;
}

// Older servers still return retired scopes. Keep existing keys auditable but
// never offer these permissions for new keys, even to administrators.
export function availableScopes(scopes: Scope[], isAdmin: boolean) {
  return scopes.filter(({ id, admin_only }) =>
    !id.startsWith("address-books:") && (isAdmin || !admin_only));
}

export function isConsoleOperation(path: string) {
  return !path.split("/").includes("address-books");
}
