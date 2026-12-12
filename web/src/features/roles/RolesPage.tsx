import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@cloudflare/kumo/components/button";
import { Table } from "@cloudflare/kumo/components/table";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { ArrowClockwise, Plus, Users } from "@phosphor-icons/react";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { TableScrollRegion } from "../../components/TableScrollRegion";
import { TableState } from "../../components/TableState";
import { apiGet, apiPut, http } from "../../lib/api";
import { getAuthSessionId } from "../../lib/auth";
import {
  adminProfiles, adminScope, rolePath,
  type NamedRole, type RoleKind, type RolePage,
} from "./model";
import { pageSize, roleError, RolePager, RoleSearch } from "./RoleControls";
import { RoleEditor } from "./RoleEditor";
import { RoleMembers } from "./RoleMembers";
import { accessFor, editableRole, scopeNames } from "./adminPermissions";
import { PermissionSummary } from "./RolePermissions";
import { checkControlRole, controlMode } from "./controlApi";
import { restrictionLabels, validControlRole, type ControlMode } from "./controlPolicy";

type Action =
  | { action: "edit"; role?: NamedRole }
  | { action: "members" | "toggle" | "delete"; role: NamedRole };

function RoleSummary({ kind, role, mode }: { kind: RoleKind; role: NamedRole; mode?: ControlMode }) {
  const { t } = useTranslation();
  if (kind === "control") {
    if (!validControlRole(role, mode)) return <span className="text-kumo-warning">{t("roleUnsupported")}</span>;
    return <span className="whitespace-normal">{restrictionLabels(role.info, t)}</span>;
  }
  const scope = adminScope(role);
  if (!scope) {
    if (editableRole(role)) {
      const access = accessFor(role);
      return (
        <details className="whitespace-normal">
          <summary className="cursor-pointer text-kumo-link">
            {t(access.permissions.length ? "roleCustom" : "roleEmpty")} · {t(scopeNames[access.type])}
          </summary>
          <div className="mt-2"><PermissionSummary access={access} /></div>
        </details>
      );
    }
    const details = [
      role.type === 1 ? t("roleAllResources") : role.type === 2 ? t("roleOwner") : "",
      ...(role.user_groups ?? []), ...(role.device_groups ?? []),
      role.unassigned ? t("roleUnassigned") : "",
    ].filter(Boolean);
    return (
      <div>
        {role.permissions?.length ? `${t("roleCustom")} · ${role.permissions.join(", ")}` : t("roleEmpty")}
        {details.length > 0 && <div className="mt-1 text-xs leading-5 text-kumo-subtle">{details.join(" · ")}</div>}
        <p className="mt-1 whitespace-normal text-xs leading-5 text-kumo-subtle">{t("roleUnsupported")}</p>
      </div>
    );
  }
  const groups = scope === "devices" ? role.device_groups : role.user_groups;
  return (
    <div>
      <div>{t(adminProfiles[scope].label)}</div>
      <div className="mt-1 text-xs leading-5 text-kumo-subtle">
        {scope === "audit" ? t("roleGlobal") : groups?.join(" · ") || t("roleEmpty")}
      </div>
    </div>
  );
}

export default function RolesPage({ kind }: { kind: RoleKind }) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const toast = useKumoToastManager();
  const [current, setCurrent] = useState<Action>();
  const [page, setPage] = useState(1);
  const [name, setName] = useState("");
  const [filter, setFilter] = useState("");
  const isAdminRole = kind === "admin";
  const title = t(isAdminRole ? "adminRoles" : "controlRoles");
  const path = rolePath(kind);
  const baseKey = ["named-roles", getAuthSessionId(), kind];
  const capabilities = useQuery({
    queryKey: ["control-capabilities", getAuthSessionId()],
    queryFn: ({ signal }) => controlMode(signal),
    enabled: !isAdminRole,
  });
  const mode = !isAdminRole && capabilities.isSuccess && !capabilities.isFetching ? capabilities.data : undefined;
  const roles = useQuery({
    queryKey: [...baseKey, page, name, filter],
    queryFn: ({ signal }) => apiGet<RolePage<NamedRole>>(path, {
      current: page, pageSize, name: name || undefined,
      [isAdminRole ? "type" : "status"]: filter || undefined,
    }, signal),
  });

  const saved = () => {
    setCurrent(undefined);
    toast.add({ title: t("operationSuccess"), variant: "success" });
    void qc.invalidateQueries({ queryKey: baseKey });
  };

  const confirm = useMutation({
    mutationFn: async ({ role, action }: { role: NamedRole; action: "toggle" | "delete" }) => {
      if (!isAdminRole) await checkControlRole(role, mode);
      const guids = [role.guid];
      if (action === "delete") await http.delete(path, { data: { guids } });
      else await apiPut(`${path}/enable`, { guids, disable: role.status === 1 });
    },
    onSuccess: (_, { action }) => {
      if (page > 1 && roles.data?.data.length === 1 && (action === "delete" || filter)) setPage(page - 1);
      saved();
    },
  });
  const pending = current?.action === "delete" || current?.action === "toggle" ? current : undefined;
  const confirmLabel = t(pending?.action === "delete" ? "delete" : pending?.role.status === 1 ? "roleDisable" : "roleEnable");

  const canChange = (role: NamedRole) => isAdminRole || (roles.isSuccess && validControlRole(role, mode));
  const description = pending && t(pending.action === "delete" ? "roleDeleteHint" : "roleToggleHint", { name: pending.role.name });
  return (
    <div className="space-y-4">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-2xl font-semibold">{title}</h1>
          <p className="mt-1 max-w-3xl text-sm leading-6 text-kumo-subtle">{t(isAdminRole ? "adminRolesHint" : "controlRolesHint")}</p>
        </div>
        <Button variant="primary" icon={<Plus aria-hidden />} disabled={!isAdminRole && !mode} onClick={() => setCurrent({ action: "edit" })}>
          {t("roleCreate")}
        </Button>
      </header>
      <div className="admin-filter-panel flex flex-wrap items-center gap-3 border border-kumo-line p-4">
        <RoleSearch label={t("roleSearch")} onSearch={(term) => { setPage(1); setName(term); }} />
        <select className="min-h-9 rounded-lg border border-kumo-line bg-kumo-base px-3 text-sm"
          aria-label={t(isAdminRole ? "roleScope" : "status")} value={filter}
          onChange={(event) => { setFilter(event.target.value); setPage(1); }}>
          <option value="">{t("all")}</option>
          <option value="1">{t(isAdminRole ? "roleAllResources" : "enabled")}</option>
          {isAdminRole && <option value="2">{t("roleOwner")}</option>}
          <option value={isAdminRole ? "3" : "0"}>{t(isAdminRole ? "roleGrouped" : "disabled")}</option>
        </select>
        <Button variant="secondary" disabled={roles.isFetching || capabilities.isFetching} className="ml-auto"
          onClick={() => { void roles.refetch(); if (!isAdminRole) void capabilities.refetch(); }} title={t("refresh")} aria-label={t("refresh")}>
          <ArrowClockwise size={16} aria-hidden />
        </Button>
      </div>
      {!isAdminRole && capabilities.isError && (
        <TableState tone="error">{roleError(capabilities.error, t, kind)} · {t("controlReadOnly")}</TableState>
      )}
      {!isAdminRole && mode && (
        <p className="max-w-4xl text-xs leading-5 text-kumo-subtle">{t(mode === "extended" ? "controlCompatibility" : "controlLegacy")}</p>
      )}
      <div className="admin-surface overflow-hidden border border-kumo-line">
        <TableScrollRegion label={title} className="resource-table">
          <Table className="max-sm:[&_thead]:sr-only max-sm:[&_tr]:grid max-sm:[&_tr]:gap-2 max-sm:[&_tr]:p-4 max-sm:[&_td]:max-w-full max-sm:[&_td]:p-0 sm:min-w-[42rem] [&_th]:whitespace-nowrap [&_td]:align-middle">
            <Table.Header>
              <Table.Row>
                <Table.Head>{t("name")}</Table.Head>
                <Table.Head>{t(isAdminRole ? "roleScope" : "roleRestrictions")}</Table.Head>
                {!isAdminRole && <Table.Head>{t("status")}</Table.Head>}
                <Table.Head>{t("actions")}</Table.Head>
              </Table.Row>
            </Table.Header>
            <Table.Body>
              {roles.data?.data.map((role) => (
                <Table.Row key={role.guid}>
                  <Table.Cell className="max-w-56 [overflow-wrap:anywhere]">
                    <div className="font-medium">{role.name}</div>
                    {role.note && <p className="mt-1 text-xs leading-5 text-kumo-subtle">{role.note}</p>}
                  </Table.Cell>
                  <Table.Cell className="max-w-96 [overflow-wrap:anywhere]">{!isAdminRole && capabilities.isFetching
                    ? t("loading") : <RoleSummary kind={kind} role={role} mode={mode} />}</Table.Cell>
                  {!isAdminRole && (
                    <Table.Cell className={role.status === 1 ? "text-kumo-success" : "text-kumo-subtle"}>
                      {role.status === 1 || role.status === 0 ? t(role.status === 1 ? "enabled" : "disabled") : "—"}
                    </Table.Cell>
                  )}
                  <Table.Cell>
                    <div className="flex flex-wrap items-center gap-1">
                      <Button size="sm" variant="secondary" disabled={!canChange(role)} onClick={() => setCurrent({ action: "members", role })}>
                        <Users size={16} aria-hidden />{t("roleMembers")}
                      </Button>
                      <Button size="sm" variant="ghost" disabled={isAdminRole ? !editableRole(role) : !canChange(role)}
                        onClick={() => setCurrent({ action: "edit", role })}>{t("edit")}</Button>
                      {!isAdminRole && (
                        <Button size="sm" variant="ghost" disabled={!canChange(role)} onClick={() => { confirm.reset(); setCurrent({ action: "toggle", role }); }}>
                          {t(role.status === 1 ? "roleDisable" : "roleEnable")}
                        </Button>
                      )}
                      <Button size="sm" variant="secondary-destructive" disabled={!canChange(role)} onClick={() => { confirm.reset(); setCurrent({ action: "delete", role }); }}>
                        {t("delete")}
                      </Button>
                    </div>
                  </Table.Cell>
                </Table.Row>
              ))}
            </Table.Body>
          </Table>
        </TableScrollRegion>
        {roles.isPending && <TableState tone="loading">{t("loading")}</TableState>}
        {roles.error && <TableState tone="error">{roleError(roles.error, t, kind)}</TableState>}
        {roles.data?.data.length === 0 && <TableState tone="empty">{t(name || filter ? "noMatchingRecords" : "noData")}</TableState>}
        {roles.data && (
          <div className="border-t border-kumo-line px-4 py-3">
            <RolePager page={page} total={roles.data.total} setPage={setPage} />
          </div>
        )}
      </div>

      {current?.action === "edit" && <RoleEditor kind={kind} mode={mode} role={current.role} onClose={() => setCurrent(undefined)} onSaved={saved} />}
      {current?.action === "members" && <RoleMembers kind={kind} mode={mode} role={current.role} onClose={() => setCurrent(undefined)} />}
      {pending && (
        <ConfirmDialog open title={confirmLabel}
          description={!isAdminRole && validControlRole(pending.role, mode)
            ? [description, restrictionLabels(pending.role.info, t), t("controlRolesHint")].join(" · ")
            : description ?? ""}
          confirmLabel={confirmLabel} cancelLabel={t("cancel")} destructive={pending.action === "delete"}
          loading={confirm.isPending} error={roleError(confirm.error, t, kind)}
          onOpenChange={(open) => { if (!open && !confirm.isPending) setCurrent(undefined); }}
          onConfirm={() => confirm.mutate({ role: pending.role, action: pending.action === "delete" ? "delete" : "toggle" })} />
      )}
    </div>
  );
}
