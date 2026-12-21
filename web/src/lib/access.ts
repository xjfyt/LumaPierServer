const ADMIN_ROUTE = "*";

export function hasAdminAccess(routeNames?: readonly string[]): boolean {
  return routeNames?.includes(ADMIN_ROUTE) ?? false;
}

export type RestrictedConsoleRole = "audit" | "devices" | "delegated";

export function restrictedConsoleRole(
  routeNames?: readonly string[],
  location?: string,
): RestrictedConsoleRole | undefined {
  const roles: RestrictedConsoleRole[] = [];
  if (routeNames?.includes("AuditReader")) roles.push("audit");
  if (routeNames?.includes("DeviceGroupOperator")) roles.push("devices");
  if (routeNames?.includes("ScopedAdministrator")) roles.push("delegated");
  // A restricted account must stay restricted even when the requested page is outside its scopes.
  return (location && roles.find((role) => canAccessConsolePath(location, false, role))) || roles[0];
}

export function authenticatedHome(isAdmin: boolean, role?: RestrictedConsoleRole): string {
  if (isAdmin) return "/overview";
  if (role === "audit") return "/console-audit";
  if (role === "devices") return "/peers";
  if (role === "delegated") return "/delegated-admin";
  return "/my/peer";
}

export function destinationAfterLogin(routeNames?: readonly string[], requestedPath = ""): string {
  const isAdmin = hasAdminAccess(routeNames);
  const role = restrictedConsoleRole(routeNames, requestedPath);
  if (requestedPath && requestedPath !== "/" && canAccessConsolePath(requestedPath, isAdmin, role)) {
    return requestedPath;
  }
  return authenticatedHome(isAdmin, role);
}

export function canAccessConsolePath(
  location: string,
  isAdmin: boolean,
  role?: RestrictedConsoleRole,
): boolean {
  if (
    !location.startsWith("/") ||
    location.startsWith("//") ||
    location.includes("\\")
  ) {
    return false;
  }
  const pathname = location.split(/[?#]/, 1)[0];
  // Retired inventory links may still be bookmarked or passed to the login page.
  if (/^\/(?:my\/)?(?:address_book(?:_collection(?:_rule)?)?|tags?)(?:\/|$)/i.test(pathname)) return false;
  if (pathname === "/delegated-admin") return role === "delegated";
  if (pathname === "/my/accessible") return !isAdmin && !role;
  if (isAdmin) return true;
  if (role === "delegated") return pathname === "/";
  if (role === "audit") {
    return ["/", "/console-audit", "/login_log", "/audit_conn", "/audit_file", "/audit_alarm"].includes(pathname);
  }
  if (role === "devices") return pathname === "/" || pathname === "/peers";
  return (
    pathname === "/" ||
    pathname === "/my" ||
    pathname.startsWith("/my/") ||
    pathname === "/messages" ||
    pathname === "/developer/keys" ||
    pathname === "/developer/sdks" ||
    pathname === "/developer/openapi" ||
    pathname.startsWith("/oauth/")
  );
}
