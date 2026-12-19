import { lazy } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "@cloudflare/kumo/components/button";
import { Toasty } from "@cloudflare/kumo/components/toast";
import { Navigate, Route, Routes, useLocation } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { AppShell } from "./components/AppShell";
import { DeviceAdmissionPage } from "./pages/DeviceAdmissionPage";
import { DelegatedAdminPage } from "./pages/DelegatedAdminPage";
import { EnrollTotpPage } from "./pages/EnrollTotpPage";
import { MyProfilePage } from "./pages/MyProfilePage";
import { OAuthActionPage } from "./pages/OAuthActionPage";
import { OverviewPage } from "./pages/OverviewPage";
import { storagePath } from "./lib/storageProfiles";
import { ResourcePage } from "./resource/ResourcePage";
import { PeerInfoDrawer } from "./components/PeerInfoDrawer";
import type { ResourceConfig } from "./resource/types";
import { ALL_RESOURCES, resourcePath } from "./resource/registry";
import { apiGet } from "./lib/api";
import { currentUserQueryKey } from "./lib/auth";
import {
  authenticatedHome,
  canAccessConsolePath,
  hasAdminAccess,
  restrictedConsoleRole,
  type RestrictedConsoleRole,
} from "./lib/access";

// Keep every role's landing page available without a second route request.
const AddressBookPage = lazy(() => import("./pages/AddressBookPage").then((m) => ({ default: m.AddressBookPage })));
const BlocklistPage = lazy(() => import("./pages/BlocklistPage").then((m) => ({ default: m.BlocklistPage })));
const ConsoleAuditRetention = lazy(() => import("./pages/ConsoleAuditRetention").then((m) => ({ default: m.ConsoleAuditRetention })));
const DiagnosticsPage = lazy(() => import("./pages/DiagnosticsPage").then((m) => ({ default: m.DiagnosticsPage })));
const GeoRoutingPage = lazy(() => import("./pages/GeoRoutingPage").then((m) => ({ default: m.GeoRoutingPage })));
const MessageCenterPage = lazy(() => import("./pages/MessageCenterPage").then((m) => ({ default: m.MessageCenterPage })));
const NotificationRoutingPage = lazy(() => import("./pages/NotificationRoutingPage").then((m) => ({ default: m.NotificationRoutingPage })));
const RecordingStorageSelection = lazy(() => import("./pages/RecordingStorageSelection").then((m) => ({ default: m.RecordingStorageSelection })));
const ServerCommandsPage = lazy(() => import("./pages/ServerCommandsPage").then((m) => ({ default: m.ServerCommandsPage })));
const StorageSettingsPage = lazy(() => import("./pages/StorageSettingsPage").then((m) => ({ default: m.StorageSettingsPage })));
const SystemSettingsPage = lazy(() => import("./pages/SystemSettingsPage").then((m) => ({ default: m.SystemSettingsPage })));
const WebClientSettingsPage = lazy(() => import("./pages/WebClientSettingsPage").then((m) => ({ default: m.WebClientSettingsPage })));
const SelfSignedClientPage = lazy(() => import("./features/self-signed-client/SelfSignedClientPage").then((m) => ({ default: m.SelfSignedClientPage })));
const DeveloperPage = lazy(() => import("./features/developer/DeveloperPage").then((m) => ({ default: m.DeveloperPage })));
const RolesPage = lazy(() => import("./features/roles/RolesPage"));

interface CurrentUserAccess {
  route_names?: string[];
  device_groups?: { id: number; name: string }[];
  username?: string;
  nickname?: string;
  must_enroll_totp?: boolean;
  tfa_enabled?: boolean;
}

function resourceForRole(resource: ResourceConfig, role?: RestrictedConsoleRole, groups?: CurrentUserAccess["device_groups"]): ResourceConfig {
  if (role === "audit") return { ...resource, canDelete: false };
  if (role === "devices" && resource.name === "peers") {
    const fields = resource.fields.filter(({ name }) => name === "alias");
    const options = groups?.map(({ id, name }) => ({ value: id, label: name, literal: true }));
    if (options && options.length > 1) {
      fields.push({ name: "group_id", label: "targetDeviceGroup", type: "select", options });
    }
    return {
      ...resource,
      canDelete: false,
      columns: resource.columns
        .filter(({ key }) => key !== "__peer_actions")
        .map((column) => column.key === "id"
          ? { ...column, render: (row) => <PeerInfoDrawer row={row} /> }
          : column),
      fields,
      filters: resource.filters?.map((field) => field.name === "group_id" && options?.length
        ? { ...field, type: "select", label: "targetDeviceGroup", options }
        : field),
    };
  }
  return resource;
}

export default function AuthenticatedApp() {
  return (
    <Toasty container={document.getElementById("console-toast-layer") ?? undefined}>
      <AuthenticatedRoutes />
    </Toasty>
  );
}

function AuthenticatedRoutes() {
  const { t } = useTranslation();
  const location = useLocation();
  const currentUser = useQuery({
    queryKey: currentUserQueryKey(),
    queryFn: () => apiGet<CurrentUserAccess>("/api/admin/user/current"),
  });

  if (currentUser.isPending) {
    return (
      <div
        className="flex min-h-full items-center justify-center bg-kumo-base p-6 text-sm text-kumo-subtle"
        role="status"
      >
        {t("loading")}
      </div>
    );
  }

  if (currentUser.isError || !currentUser.data) {
    return (
      <div className="flex min-h-full items-center justify-center bg-kumo-base p-6 text-kumo-default">
        <div className="max-w-md text-center">
          <h1 className="text-xl font-semibold">{t("adminLoadFailed")}</h1>
          <Button className="mt-5" onClick={() => void currentUser.refetch()}>
            {t("reloadPage")}
          </Button>
        </div>
      </div>
    );
  }

  if (currentUser.data.must_enroll_totp) return <EnrollTotpPage />;

  const isAdmin = hasAdminAccess(currentUser.data.route_names);
  const role = restrictedConsoleRole(currentUser.data.route_names, location.pathname);
  const home = authenticatedHome(isAdmin, role);
  if (!canAccessConsolePath(location.pathname, isAdmin, role)) {
    return <Navigate to={home} replace />;
  }

  return (
    <Routes>
      <Route element={
        <AppShell
          isAdmin={isAdmin}
          routeNames={currentUser.data.route_names}
          accountName={currentUser.data.nickname || currentUser.data.username}
          showTotpReminder={isAdmin && currentUser.data.tfa_enabled === false}
        />
      }>
        <Route path="/" element={<Navigate to={home} replace />} />
        <Route path="/overview" element={<OverviewPage />} />
        <Route path="/blocklist" element={<BlocklistPage />} />
        <Route path="/device-admission" element={<DeviceAdmissionPage />} />
        <Route path="/delegated-admin" element={<DelegatedAdminPage />} />
        <Route path="/admin-roles" element={<RolesPage key="admin" kind="admin" />} />
        <Route path="/control-roles" element={<RolesPage key="control" kind="control" />} />
        <Route path="/diagnostics" element={<DiagnosticsPage />} />
        <Route path="/my" element={<MyProfilePage />} />
        <Route path="/my/address_book" element={<AddressBookPage />} />
        <Route path="/messages" element={<MessageCenterPage />} />
        <Route
          path="/notification-routing"
          element={<NotificationRoutingPage />}
        />
        <Route path="/settings" element={<SystemSettingsPage />} />
        <Route path={storagePath} element={<StorageSettingsPage />} />
        <Route path="/self-signed-client" element={<SelfSignedClientPage />} />
        <Route path="/developer/keys" element={<DeveloperPage section="keys" isAdmin={isAdmin} />} />
        <Route path="/developer/sdks" element={<DeveloperPage section="sdks" isAdmin={isAdmin} />} />
        <Route path="/developer/openapi" element={<DeveloperPage section="openapi" isAdmin={isAdmin} />} />
        <Route path="/serverCmd" element={<ServerCommandsPage />} />
        <Route path="/geo-routing" element={<GeoRoutingPage />} />
        <Route
          path="/webclient-settings"
          element={<WebClientSettingsPage />}
        />
        <Route path="/oauth/:code" element={<OAuthActionPage />} />
        <Route
          path="/oauth/bind/:code"
          element={<Navigate to="/my#login-methods" replace />}
        />
        {ALL_RESOURCES.filter((resource) => resource.name !== "my_address_book").map((resource) => (
          <Route
            key={resource.name}
            path={resourcePath(resource)}
            element={
              <ResourcePage
                key={JSON.stringify([resource.name, location.search, currentUser.data.username,
                  // A search can reopen the same URL after the local device view changed.
                  resource.name === "peers" ? location.key : null])}
                watchAccount={resource.name === "peers" ? currentUser.data.username : undefined}
                cfg={resourceForRole(resource, role, currentUser.data.device_groups)}
                accessScope={isAdmin ? "admin" : role ?? "member"}
                beforeTable={isAdmin && (
                  resource.name === "console-audit" ? <ConsoleAuditRetention /> :
                  resource.name === "record_file" ? <RecordingStorageSelection /> : undefined
                )}
              />
            }
          />
        ))}
      </Route>
      <Route path="*" element={<Navigate to={home} replace />} />
    </Routes>
  );
}
