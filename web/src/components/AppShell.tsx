import { Suspense, useEffect, useMemo, useRef, useState } from "react";
import type { ComponentType } from "react";
import { Link, NavLink, Outlet, useLocation, useNavigate } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { Banner } from "@cloudflare/kumo/components/banner";
import { Button } from "@cloudflare/kumo/components/button";
import { cn } from "@cloudflare/kumo/utils";
import { useViewEntrance } from "../lib/useViewEntrance";
import {
  SquaresFour,
  ClockCounterClockwise,
  Desktop,
  FileText,
  FlowArrow,
  GearSix,
  GlobeHemisphereWest,
  HardDrives,
  Key,
  List,
  Monitor,
  Moon,
  Rows,
  SlidersHorizontal,
  Sun,
  SignOut,
  Bell,
  WarningCircle,
  CaretDown,
  CaretRight,
  ShareNetwork,
  ShieldCheck,
  Terminal,
  Ticket,
  SignIn,
  PlugsConnected,
  Prohibit,
  Pulse,
  User,
  Users,
  UsersThree,
  VideoCamera,
  X,
} from "@phosphor-icons/react";
import { clearToken, getAuthSessionId } from "../lib/auth";
import { canAccessConsolePath, restrictedConsoleRole, type RestrictedConsoleRole } from "../lib/access";
import { AppTitle, useAppBranding } from "../lib/adminTitle";
import { storagePath } from "../lib/storageProfiles";
import { getMode, setMode } from "../lib/theme";
import { selfSignedEnabled, useFeatures } from "../features/self-signed-client/api";
import {
  ADMIN_RESOURCES,
  MY_RESOURCES,
  resourcePath,
} from "../resource/registry";
import { LanguageSelect } from "./LanguageSelect";
import { ConsoleSearch } from "./ConsoleSearch";
import { useUnreadMessages } from "../lib/unreadMessages";

type IconType = ComponentType<{ size?: number; weight?: "regular" | "fill" }>;

/// Sidebar icon per nav key (titleKey). Every configured route should have
/// a real icon so collapsed navigation remains recognizable.
const NAV_ICONS: Record<string, IconType> = {
  overview: SquaresFour,
  deviceAccess: Desktop,
  auditRecords: ClockCounterClockwise,
  orgAccounts: UsersThree,
  operationsSecurity: ShieldCheck,
  systemOps: GearSix,
  policyDeployment: SlidersHorizontal,
  mySpace: User,
  messageNotifications: Bell,
  developerAccess: Terminal,
  myInfo: User,
  messageCenter: Bell,
  notificationRouting: FlowArrow,
  myPeers: Desktop,
  accessibleDevices: Monitor,
  myShareRecords: ShareNetwork,
  myLoginLogs: ClockCounterClockwise,
  users: Users,
  groups: UsersThree,
  adminRoles: ShieldCheck,
  controlRoles: SlidersHorizontal,
  deviceGroups: HardDrives,
  deploymentTokens: Ticket,
  deploymentEvents: ClockCounterClockwise,
  strategies: SlidersHorizontal,
  strategyAssignments: Rows,
  devices: Monitor,
  oauth: Key,
  deviceAdmission: ShieldCheck,
  blocklistTitle: Prohibit,
  shareRecords: ShareNetwork,
  userTokens: Ticket,
  loginLogs: SignIn,
  activeConnections: PlugsConnected,
  auditConn: PlugsConnected,
  auditFile: FileText,
  auditAlarm: WarningCircle,
  consoleAudit: ShieldCheck,
  delegationTitle: UsersThree,
  recordFiles: VideoCamera,
  serverCommands: Terminal,
  geoRouting: GlobeHemisphereWest,
  systemSettings: GearSix,
  storageConfiguration: HardDrives,
  diagnostics: Pulse,
  webClientSettings: SlidersHorizontal,
  selfSignedClients: ShieldCheck,
  developerKeys: Key,
  developerSdks: Terminal,
  developerOpenapi: FileText,
};

interface NavItem {
  to: string;
  key: string;
  end?: boolean;
  feature?: "self_signed_client";
}

const adminItem = (key: string): NavItem => {
  const resource = ADMIN_RESOURCES.find((item) => item.titleKey === key);
  return { to: resource ? resourcePath(resource) : `/${key}`, key };
};

const myItem = (key: string): NavItem => {
  const resource = MY_RESOURCES.find((item) => item.titleKey === key);
  return { to: resource ? resourcePath(resource) : `/${key}`, key };
};

// Placement and permission checks are independent. The same visible routes
// feed the keyboard palette, breadcrumbs and both navigation layouts.
const navSections = (isAdmin: boolean): { key: string; items: NavItem[] }[] => [
  {
    key: "workspace",
    items: isAdmin ? [
      { to: "/overview", key: "overview" },
      adminItem("activeConnections"),
      { to: "/device-admission", key: "deviceAdmission" },
    ] : [
      myItem("myPeers"),
      myItem("accessibleDevices"),
    ],
  },
  {
    key: "deviceAccess",
    items: [
      adminItem("devices"),
      adminItem("deviceGroups"),
      adminItem("shareRecords"),
    ],
  },
  {
    key: "orgAccounts",
    items: [
      { to: "/delegated-admin", key: "delegationTitle" },
      adminItem("users"),
      adminItem("groups"),
      { to: "/admin-roles", key: "adminRoles" },
      { to: "/control-roles", key: "controlRoles" },
    ],
  },
  {
    key: "operationsSecurity",
    items: [
      { to: "/diagnostics", key: "diagnostics" },
      { to: "/blocklist", key: "blocklistTitle" },
      { to: "/serverCmd", key: "serverCommands" },
      { to: "/geo-routing", key: "geoRouting" },
      adminItem("userTokens"),
    ],
  },
  {
    key: "auditRecords",
    items: [
      adminItem("consoleAudit"),
      adminItem("loginLogs"),
      adminItem("auditConn"),
      adminItem("auditFile"),
      adminItem("auditAlarm"),
      adminItem("recordFiles"),
    ],
  },
  {
    key: "policyDeployment",
    items: [
      { ...adminItem("deploymentTokens"), end: true },
      adminItem("deploymentEvents"),
      adminItem("strategies"),
      adminItem("strategyAssignments"),
    ],
  },
  {
    key: "systemOps",
    items: [
      { to: "/settings", key: "systemSettings" },
      adminItem("oauth"),
      { to: storagePath, key: "storageConfiguration" },
      { to: "/webclient-settings", key: "webClientSettings" },
      { to: "/self-signed-client", key: "selfSignedClients", feature: "self_signed_client" },
    ],
  },
  {
    key: "messageNotifications",
    items: [
      { to: "/messages", key: "messageCenter" },
      { to: "/notification-routing", key: "notificationRouting" },
    ],
  },
  {
    key: "developerAccess",
    items: [
      { to: "/developer/keys", key: "developerKeys" },
      { to: "/developer/sdks", key: "developerSdks" },
      { to: "/developer/openapi", key: "developerOpenapi" },
    ],
  },
  {
    key: "mySpace",
    items: [
      { to: "/my", key: "myInfo", end: true },
      ...(isAdmin ? [myItem("myPeers")] : []),
      myItem("myShareRecords"),
      myItem("myLoginLogs"),
    ],
  },
];

const isItemActive = (pathname: string, item: NavItem) => {
  if (item.end) return pathname === item.to;
  return pathname === item.to || pathname.startsWith(`${item.to}/`);
};

const MOBILE_QUERY = "(max-width: 767px)";
const TOTP_REMINDER_SKIP_KEY = "admin-totp-reminder-skip-session";
const RESTRICTED_ROLE_LABEL: Record<RestrictedConsoleRole, string> = {
  audit: "consoleRoleAuditReader",
  devices: "consoleRoleOperator",
  delegated: "consoleRoleScopedAdministrator",
};

function MessageShortcut() {
  const { t } = useTranslation();
  const inbox = useUnreadMessages();
  const count = inbox.isError ? undefined : inbox.data?.unread;
  const label = count == null ? t("messageCenter") : `${t("messageCenter")} · ${t("messageUnreadCount", { count })}`;
  return (
    <Link to="/messages" aria-label={label} title={label}
      className="relative grid size-11 place-items-center rounded-lg md:size-9">
      <Bell size={19} aria-hidden />
      {count != null && count > 0 && (
        <span aria-hidden className="absolute right-0 top-0.5 min-w-4 rounded-full border-2 border-kumo-base bg-rose-600 px-1 text-center text-[10px] font-bold leading-4 text-white">
          {count > 99 ? "99+" : count}
        </span>
      )}
    </Link>
  );
}

// A lazy route starts its entrance after Suspense resolves, not while the
// loading message is on screen. Never remount forms to replay motion.
function WorkspacePage({ isAdmin }: { isAdmin: boolean }) {
  const { pathname } = useLocation();
  const page = useViewEntrance(pathname, true);
  return (
    <div ref={page} className="admin-page min-w-0">
      <Outlet context={isAdmin} />
    </div>
  );
}

export function AppShell({
  isAdmin,
  routeNames,
  accountName,
  showTotpReminder,
}: {
  isAdmin: boolean;
  routeNames?: readonly string[];
  accountName?: string;
  showTotpReminder: boolean;
}) {
  const { t } = useTranslation();
  const features = useFeatures(isAdmin);
  const showSelfSignedClients = selfSignedEnabled(features.data);
  const { title: appTitle, logoUrl } = useAppBranding();
  const navigate = useNavigate();
  const location = useLocation();
  const authSession = getAuthSessionId();
  const [skippedTotpSession, setSkippedTotpSession] = useState(
    () => localStorage.getItem(TOTP_REMINDER_SKIP_KEY),
  );
  const skipTotpReminder = () => {
    localStorage.setItem(TOTP_REMINDER_SKIP_KEY, authSession);
    setSkippedTotpSession(authSession);
  };
  const [desktopCollapsed, setDesktopCollapsed] = useState(() => localStorage.getItem("lumapier:sidebar") === "compact");
  const [isMobile, setIsMobile] = useState(
    () =>
      typeof window !== "undefined" &&
      window.matchMedia(MOBILE_QUERY).matches,
  );
  const [mobileNavOpen, setMobileNavOpen] = useState(false);
  const mobileNavRef = useRef<HTMLDivElement>(null);
  const mobileNavToggleRef = useRef<HTMLButtonElement>(null);
  const mobileNavWasOpen = useRef(false);
  const focusWorkspaceAfterNavigation = useRef(false);
  const workspaceRef = useRef<HTMLElement>(null);
  const [dark, setDark] = useState(() => getMode() === "dark");
  const visibleNavSections = useMemo(
    () =>
      navSections(isAdmin).map((section) => ({
        ...section,
        items: section.items.filter((item) =>
          canAccessConsolePath(item.to, isAdmin, restrictedConsoleRole(routeNames, item.to)) &&
          (!item.feature || showSelfSignedClients),
        ),
      })).filter((section) => section.items.length > 0),
    [isAdmin, routeNames, showSelfSignedClients],
  );
  const [openSections, setOpenSections] = useState<Record<string, boolean>>(
    () =>
      Object.fromEntries(
        visibleNavSections.map((section) => [
          section.key,
          section.key === "workspace" || (isAdmin
            ? ["deviceAccess", "orgAccounts"].includes(section.key)
            : !!restrictedConsoleRole(routeNames) || section.key === "mySpace") ||
            section.items.some((item) => isItemActive(location.pathname, item)),
        ]),
      ),
  );

  useEffect(() => {
    const media = window.matchMedia(MOBILE_QUERY);
    const syncViewport = (matches: boolean) => {
      setIsMobile(matches);
      setMobileNavOpen(false);
    };
    syncViewport(media.matches);
    const onChange = (event: MediaQueryListEvent) => {
      syncViewport(event.matches);
    };
    media.addEventListener("change", onChange);
    return () => media.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    if (!mobileNavOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setMobileNavOpen(false);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [mobileNavOpen]);

  useEffect(() => {
    if (isMobile) setMobileNavOpen(false);
  }, [isMobile, location.pathname, location.search]);

  useEffect(() => {
    if (!location.hash) workspaceRef.current?.scrollTo(0, 0);
  }, [location.key, location.hash]);

  useEffect(() => {
    if (!isMobile) {
      mobileNavWasOpen.current = false;
      focusWorkspaceAfterNavigation.current = false;
      return;
    }
    if (mobileNavOpen) {
      mobileNavWasOpen.current = true;
      const frame = window.requestAnimationFrame(() => {
        mobileNavRef.current
          ?.querySelector<HTMLElement>("button:not([disabled]), a[href]")
          ?.focus();
      });
      return () => window.cancelAnimationFrame(frame);
    }
    if (!mobileNavWasOpen.current) return;
    mobileNavWasOpen.current = false;
    const focusTarget = focusWorkspaceAfterNavigation.current ? workspaceRef : mobileNavToggleRef;
    focusWorkspaceAfterNavigation.current = false;
    const frame = window.requestAnimationFrame(() => {
      focusTarget.current?.focus({ preventScroll: true });
    });
    return () => window.cancelAnimationFrame(frame);
  }, [isMobile, mobileNavOpen]);

  const toggleTheme = () => {
    const next = !dark;
    setDark(next);
    setMode(next ? "dark" : "light");
  };

  const logout = () => {
    clearToken();
    navigate("/login", { replace: true });
  };

  const closeMobileNav = () => {
    if (isMobile) setMobileNavOpen(false);
  };

  const navCompact = !isMobile && desktopCollapsed;
  const navExpanded = isMobile ? mobileNavOpen : !desktopCollapsed;
  const activeSection = visibleNavSections.find((section) =>
    section.items.some((item) => isItemActive(location.pathname, item)),
  );
  const activeItem = activeSection?.items.find((item) =>
    isItemActive(location.pathname, item),
  );
  const activeTitle = activeItem ? t(activeItem.key) : undefined;
  const restricted = restrictedConsoleRole(routeNames, location.pathname);
  const workspace = t(isAdmin ? "platformConsole" : restricted ? "scopedConsole" : "personalConsole");
  const roleLabel = t(isAdmin ? "isAdmin" : restricted ? RESTRICTED_ROLE_LABEL[restricted] : "consoleRoleMember");
  const account = accountName && (
    <>
      <span aria-hidden className="nav-avatar grid size-8 shrink-0 place-items-center rounded-full text-sm font-semibold">
        {Array.from(accountName.trim())[0]?.toUpperCase() || <User size={17} />}
      </span>
      {!navCompact && (
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium">{accountName}</span>
          <span className="block truncate text-xs text-kumo-subtle" title={roleLabel}>{roleLabel}</span>
        </span>
      )}
    </>
  );

  useEffect(() => {
    if (!activeSection) return;
    setOpenSections((state) =>
      state[activeSection.key] ? state : { ...state, [activeSection.key]: true },
    );
  }, [location.pathname, activeSection]);

  return (
    <div className="admin-shell relative flex h-full overflow-hidden bg-kumo-base text-kumo-default"
      data-workspace={isAdmin ? "admin" : restricted ? "restricted" : "member"}>
      <AppTitle pageTitle={activeTitle} />
      <a
        href="#main-content"
        inert={isMobile && mobileNavOpen}
        onClick={(event) => {
          event.preventDefault();
          workspaceRef.current?.focus();
        }}
        className="sr-only focus:not-sr-only focus:fixed focus:left-3 focus:top-3 focus:z-50 focus:rounded-md focus:bg-kumo-elevated focus:px-3 focus:py-2 focus:text-sm focus:shadow"
      >
        {t("skipToContent")}
      </a>
      {isMobile && (
        <button
          type="button"
          tabIndex={-1}
          inert={!mobileNavOpen}
          aria-hidden
          data-open={mobileNavOpen}
          className="admin-mobile-backdrop fixed inset-0 z-30 bg-black/45"
          aria-label={t("collapseSidebar")}
          onClick={() => setMobileNavOpen(false)}
        />
      )}
      <div
        id="console-navigation"
        ref={mobileNavRef}
        onKeyDown={(event) => {
          if (!mobileNavOpen || event.key !== "Tab") return;
          const items = event.currentTarget.querySelectorAll<HTMLElement>("button:not([disabled]), a[href]");
          const first = items[0];
          const last = items[items.length - 1];
          if (event.shiftKey && event.target === first) {
            event.preventDefault();
            last?.focus();
          } else if (!event.shiftKey && event.target === last) {
            event.preventDefault();
            first?.focus();
          }
        }}
        className={cn(
          "admin-mobile-nav fixed inset-y-0 left-0 z-40 flex shrink-0 flex-col bg-kumo-base",
          "transition-transform duration-200 motion-reduce:transition-none",
          "[transition-timing-function:var(--ease-out)]",
          isMobile && !mobileNavOpen && "pointer-events-none -translate-x-full",
          isMobile && mobileNavOpen && "translate-x-0",
          !isMobile && "relative z-auto translate-x-0 transition-none",
        )}
        style={{
          width: isMobile
            ? "min(280px, calc(100vw - 48px))"
            : navCompact
              ? 64
              : 224,
        }}
        aria-label={isMobile && mobileNavOpen ? t("mainNavigation") : undefined}
        aria-modal={isMobile && mobileNavOpen ? true : undefined}
        inert={isMobile && !mobileNavOpen}
        role={isMobile && mobileNavOpen ? "dialog" : undefined}
      >
        <div
          className={cn(
            "console-brand flex h-16 shrink-0 items-center gap-2.5 px-4 text-base font-semibold",
            navCompact && "justify-center px-0",
          )}
        >
          <img src={logoUrl} alt={navCompact ? appTitle : ""} className="size-7 shrink-0 object-contain" />
          {!navCompact && (
            <span className="min-w-0 leading-5" title={appTitle}>
              <span className="block truncate">{appTitle}</span>
              <span className="block truncate text-xs font-medium tracking-normal text-kumo-subtle">{workspace}</span>
            </span>
          )}
          {isMobile && (
            <Button variant="ghost" className="ml-auto min-h-11 min-w-11" aria-label={t("collapseSidebar")} onClick={closeMobileNav}>
              <X size={18} aria-hidden />
            </Button>
          )}
        </div>
        <nav
          className="flex-1 overflow-y-auto overscroll-contain px-2 py-2"
          aria-label={t("mainNavigation")}
        >
          {visibleNavSections.map((section) => {
            const SectionIcon = NAV_ICONS[section.key] ?? Rows;
            const expanded = navCompact || (openSections[section.key] ?? true);
            const sectionActive = section.items.some((item) =>
              isItemActive(location.pathname, item),
            );
            return (
              <div key={section.key} className={section.key === "workspace" ? "nav-workspace" : "mb-1"}>
                {!navCompact && section.key !== "workspace" && (
                  <button
                    type="button"
                    className={cn(
                      "flex min-h-10 w-full items-center gap-3 px-3 py-2 text-left text-sm font-medium motion-safe:transition-colors max-md:min-h-11",
                      sectionActive && "nav-section-active",
                    )}
                    aria-expanded={expanded}
                    aria-controls={expanded ? `nav-${section.key}` : undefined}
                    onClick={() =>
                      setOpenSections((state) => ({
                        ...state,
                        [section.key]: !(state[section.key] ?? true),
                      }))
                    }
                  >
                    <SectionIcon size={18} />
                    <span className="min-w-0 flex-1 wrap-anywhere">{t(section.key)}</span>
                    <CaretDown
                      size={14}
                      className={cn(
                        "transition-transform motion-reduce:transition-none",
                        !expanded && "-rotate-90",
                      )}
                    />
                  </button>
                )}
                {expanded && (
                  <div id={`nav-${section.key}`} className={!navCompact && section.key !== "workspace" ? "nav-links" : undefined}>
                    {section.items.map((item) => (
                      <NavLink
                        key={item.to}
                        to={item.to}
                        end={item.end}
                        title={t(item.key)}
                        aria-label={t(item.key)}
                        onClick={(event) => {
                          if (!isMobile || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
                          focusWorkspaceAfterNavigation.current = location.pathname !== item.to;
                          closeMobileNav();
                        }}
                        className={({ isActive }) =>
                          cn(
                            "admin-nav-link relative my-0.5 flex min-h-10 items-center gap-3 px-3 py-2 text-sm max-md:min-h-11",
                            navCompact ? "justify-center" : section.key !== "workspace" && "nav-child min-h-9 pl-8",
                            isActive && "font-semibold",
                          )
                        }
                      >
                        {({ isActive }) => {
                          const Icon = NAV_ICONS[item.key] ?? Rows;
                          return (
                            <>
                              <Icon size={18} weight={isActive ? "fill" : "regular"} />
                              {!navCompact && (
                                <span className="min-w-0 leading-5 [overflow-wrap:anywhere]">{t(item.key)}</span>
                              )}
                            </>
                          );
                        }}
                      </NavLink>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </nav>
        {accountName && (
          canAccessConsolePath("/my", isAdmin, restricted) ? (
            <Link to="/my" className="nav-account" title={`${accountName} · ${roleLabel}`}
              aria-label={`${t("myInfo")} · ${accountName} · ${roleLabel}`} onClick={closeMobileNav}>
              {account}
              {!navCompact && <CaretRight size={14} aria-hidden />}
            </Link>
          ) : (
            <div className="nav-account" title={`${accountName} · ${roleLabel}`}>
              {account}
              {navCompact && <span className="sr-only">{accountName} · {roleLabel}</span>}
            </div>
          )
        )}
      </div>

      <div
        className="flex min-w-0 flex-1 flex-col"
        inert={isMobile && mobileNavOpen}
      >
        <header className="console-topbar flex h-14 shrink-0 items-center justify-between gap-1 px-2 sm:px-5">
          <div className="flex min-w-0 items-center gap-1 sm:gap-3">
          <Button
            ref={mobileNavToggleRef}
            variant="ghost"
            size="sm"
            className="min-h-11 min-w-11 justify-center md:min-h-0 md:min-w-0"
            onClick={() => {
              if (isMobile) setMobileNavOpen((open) => !open);
              else {
                setDesktopCollapsed(!desktopCollapsed);
                localStorage.setItem("lumapier:sidebar", desktopCollapsed ? "full" : "compact");
              }
            }}
            aria-expanded={navExpanded}
            aria-controls="console-navigation"
            aria-label={
              navExpanded ? t("collapseSidebar") : t("expandSidebar")
            }
            title={navExpanded ? t("collapseSidebar") : t("expandSidebar")}
          >
            <List size={18} />
          </Button>
          {isMobile && (
            <>
              <img className="size-6 shrink-0 min-[390px]:hidden" src={logoUrl} alt={appTitle} />
              <span className="hidden truncate text-xs font-semibold min-[390px]:block min-[414px]:text-sm" title={appTitle}>{appTitle}</span>
            </>
          )}
          {activeSection && activeTitle && (
            <div className="hidden min-w-0 items-center gap-2 text-sm md:flex">
              <span className="truncate text-kumo-subtle">{activeSection.key === "workspace" ? workspace : t(activeSection.key)}</span>
              <CaretRight size={13} className="shrink-0 text-slate-400" aria-hidden />
              <span className="truncate font-medium" title={activeTitle}>{activeTitle}</span>
            </div>
          )}
          </div>
          <div className="flex shrink-0 items-center sm:gap-1.5">
            <ConsoleSearch sections={visibleNavSections} disabled={mobileNavOpen} />
            {visibleNavSections.some((section) => section.items.some((item) => item.to === "/messages")) && <MessageShortcut />}
            <LanguageSelect />
            <Button
              variant="ghost"
              size="sm"
              className="min-h-11 min-w-11 justify-center md:min-h-0 md:min-w-0"
              onClick={toggleTheme}
              aria-label={t("theme")}
              aria-pressed={dark}
            >
              {dark ? <Sun size={18} aria-hidden /> : <Moon size={18} aria-hidden />}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              className="min-h-11 min-w-11 justify-center md:min-h-0 md:min-w-0"
              onClick={logout}
              title={t("logout")}
            >
              <SignOut size={18} />
              <span className="sr-only xl:not-sr-only">
                {t("logout")}
              </span>
            </Button>
          </div>
        </header>
        <main id="main-content" ref={workspaceRef} tabIndex={-1} className="admin-workspace min-h-0 flex-1 overflow-auto p-4 sm:p-6 xl:px-8">
          <div className="mx-auto w-full max-w-[96rem]">
            {showTotpReminder && skippedTotpSession !== authSession && (
              <Banner
                className="mb-4 [&>div]:flex-wrap [&>div>div:last-child]:max-w-full [&>div>div:last-child]:flex-wrap max-md:[&_button]:min-h-11"
                variant="alert"
                icon={<ShieldCheck size={18} />}
                title={t("adminTotpReminder")}
                action={
                  <>
                    <Banner.Action onClick={() => navigate("/my#account-security")}>
                      {t("accountSecurity")}
                    </Banner.Action>
                    <Banner.Action variant="secondary" onClick={skipTotpReminder}>
                      {t("adminTotpSkipSession")}
                    </Banner.Action>
                  </>
                }
              />
            )}
            <Suspense fallback={
              <div role="status" className="py-6 text-center text-sm text-kumo-subtle">{t("loading")}</div>
            }>
              <WorkspacePage isAdmin={isAdmin} />
            </Suspense>
          </div>
        </main>
      </div>
    </div>
  );
}
