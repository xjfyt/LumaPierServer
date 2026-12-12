import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Button } from "@cloudflare/kumo/components/button";
import { Checkbox } from "@cloudflare/kumo/components/checkbox";
import { Dialog } from "@cloudflare/kumo/components/dialog";
import { Input } from "@cloudflare/kumo/components/input";
import { DialogBody, DialogFooter, DialogHeader, dialogPanelClass, resourceFormDialogPanelClass } from "../../components/DialogLayout";
import { InlineMessage } from "../../components/InlineMessage";
import { apiGet, apiPost, apiPut } from "../../lib/api";
import { getAuthSessionId } from "../../lib/auth";
import {
  adminProfiles, adminScope, adminScopes, controlOptions, draftRole, roleMemberPath, rolePath, rolePayload,
  type AdminScope, type NamedRole, type RoleKind,
} from "./model";
import { pageSize, RolePager, roleError } from "./RoleControls";
import { accessFor, customize, customPayload, usesScope, type AdminAccess } from "./adminPermissions";
import { PermissionFields, PermissionReview } from "./RolePermissions";

function GroupPicker({ devices, names, onChange, optional }: {
  devices: boolean;
  names: string[];
  onChange: (names: string[]) => void;
  optional?: boolean;
}) {
  const { t } = useTranslation();
  const [page, setPage] = useState(1);
  const path = devices ? "/api/admin/device_group/list" : "/api/admin/group/list";
  const groups = useQuery({
    queryKey: ["role-groups", getAuthSessionId(), path, page],
    queryFn: ({ signal }) => apiGet<{ list: { id: number; name: string }[]; total: number }>(
      path, { page, page_size: pageSize }, signal,
    ),
  });
  return (
    <fieldset className="grid min-w-0 gap-3 rounded-lg border border-kumo-line p-3 [overflow-wrap:anywhere]">
      <legend className="px-1 text-sm font-medium">{t(devices ? "deviceGroups" : "groups")}</legend>
      <p className="break-words text-xs leading-5 text-kumo-subtle">
        {names.length || optional ? t("consoleGroupCount", { count: names.length }) : t("roleGroupRequired")}
      </p>
      {groups.isPending && <p role="status">{t("loading")}</p>}
      {groups.error && <InlineMessage tone="error">{groups.error.message}</InlineMessage>}
      {groups.data?.list.map(({ id, name }) => (
        <Checkbox label={name} key={id} checked={names.includes(name)} disabled={!name || (names.length >= 50 && !names.includes(name))}
          onCheckedChange={(checked) => onChange(checked ? [...names, name] : names.filter((item) => item !== name))} />
      ))}
      {groups.data && <RolePager total={groups.data.total} page={page} setPage={setPage} />}
    </fieldset>
  );
}

export function RoleEditor({ kind, role, onClose, onSaved }: {
  kind: RoleKind;
  role?: NamedRole;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState(() => draftRole(role));
  const existingCustom = kind === "admin" && !!role && !adminScope(role);
  const [access, setAccess] = useState<AdminAccess | undefined>(() => existingCustom ? accessFor(role) : undefined);
  const [reviewing, setReviewing] = useState(false);
  const payload = access ? customPayload(draft, access, role) : rolePayload(kind, draft);
  const memberPath = role ? roleMemberPath(kind, role.guid) : "";
  const affected = useQuery({
    queryKey: ["role-members", getAuthSessionId(), memberPath, "preview"],
    enabled: reviewing && !!memberPath,
    queryFn: async ({ signal }) => (await apiGet<{ total: number }>(
      memberPath, { current: 1, pageSize: 1 }, signal,
    )).total,
  });
  const save = useMutation({
    mutationFn: (data: NonNullable<typeof payload>) => role
      ? apiPut<NamedRole>(`${rolePath(kind)}/${encodeURIComponent(role.guid)}`, data)
      : apiPost<NamedRole>(rolePath(kind), data),
    onSuccess: onSaved,
  });

  return (
    <Dialog.Root open onOpenChange={(open) => { if (!open && !save.isPending) onClose(); }}>
      <Dialog className={access ? resourceFormDialogPanelClass : dialogPanelClass}>
        <DialogHeader title={t(reviewing ? "ruleReview" : role ? "roleEdit" : "roleCreate")}
          description={t(kind === "admin" ? "adminRoles" : "controlRoles")} />
        <DialogBody key={reviewing ? "review" : "edit"}>
          {reviewing && access ? (
            <div className="grid gap-3 text-sm [overflow-wrap:anywhere]">
              <p className="font-medium">{draft.name.trim()}</p>
              {draft.note && <p>{draft.note}</p>}
              <PermissionReview access={access} before={role} count={affected.data} />
              {role && affected.isFetching && <p role="status">{t("loading")}</p>}
              {role && affected.error && (
                <InlineMessage tone="error">
                  {roleError(affected.error, t)}
                  <Button size="sm" variant="secondary" onClick={() => void affected.refetch()}>{t("refresh")}</Button>
                </InlineMessage>
              )}
            </div>
          ) : (
          <div className="grid min-w-0 gap-4 text-sm">
            <label className="grid gap-1.5">
              {t("name")}
              <Input className="w-full" aria-label={t("name")} required autoFocus maxLength={128} value={draft.name}
                onChange={(event) => setDraft({ ...draft, name: event.target.value })} />
            </label>
            <label className="grid gap-1.5">
              {t("note")}
              <Input className="w-full" aria-label={t("note")} maxLength={1024} value={draft.note}
                onChange={(event) => setDraft({ ...draft, note: event.target.value })} />
            </label>
            {kind === "admin" ? (
              <>
                {!existingCustom && (
                <label className="grid gap-1.5">
                  {t("roleScope")}
                  <select aria-label={t("roleScope")} className="min-h-9 w-full rounded-lg border border-kumo-line bg-kumo-base px-2"
                    value={access ? "custom" : draft.scope} onChange={(event) => {
                      if (event.target.value === "custom") setAccess(customize(draft, role));
                      else {
                        setAccess(undefined);
                        setDraft({ ...draft, scope: event.target.value as AdminScope, groups: [] });
                      }
                    }}>
                    <option disabled value="">{t("roleChoose")}</option>
                    {adminScopes.filter((scope) => !role || adminProfiles[scope].type === role.type).map((scope) => (
                      <option key={scope} value={scope}>{t(adminProfiles[scope].label)}</option>
                    ))}
                    <option value="custom">{t("roleCustom")}</option>
                  </select>
                  {!access && draft.scope && <span className="text-xs leading-5 text-kumo-subtle">{t(adminProfiles[draft.scope].hint)}</span>}
                </label>
                )}
                {access ? (
                  <>
                    <PermissionFields access={access} editing={!!role} onChange={setAccess} />
                    {usesScope(access, "users") && (
                      <GroupPicker devices={false} names={access.user_groups}
                        onChange={(user_groups) => setAccess({ ...access, user_groups })} />
                    )}
                    {usesScope(access, "devices") && (
                      <>
                        <Checkbox label={t("roleUnassigned")} checked={access.unassigned}
                          onCheckedChange={(checked) => setAccess({ ...access, unassigned: !!checked })} />
                        <GroupPicker devices names={access.device_groups}
                          optional={access.unassigned && !access.permissions.includes(1025)}
                          onChange={(device_groups) => setAccess({ ...access, device_groups })} />
                      </>
                    )}
                  </>
                ) : (draft.scope === "users" || draft.scope === "devices") && (
                  <GroupPicker key={draft.scope} devices={draft.scope === "devices"} names={draft.groups}
                    onChange={(groups) => setDraft({ ...draft, groups })} />
                )}
              </>
            ) : (
              <fieldset className="grid gap-3">
                <legend className="font-medium">{t("roleRestrictions")}</legend>
                <p className="text-xs leading-5 text-kumo-subtle">{t("roleControlOptions")}</p>
                {controlOptions.map(([key, label]) => (
                  <Checkbox key={key} label={t(label)} checked={draft.info[key]}
                    onCheckedChange={(checked) => setDraft({ ...draft, info: { ...draft.info, [key]: checked } })} />
                ))}
              </fieldset>
            )}
          </div>
          )}
        </DialogBody>
        <DialogFooter error={roleError(save.error, t)}>
          <Button variant="secondary" disabled={save.isPending} onClick={() => {
            if (reviewing) { save.reset(); setReviewing(false); }
            else onClose();
          }}>{t(reviewing ? "ruleEditAgain" : "cancel")}</Button>
          <Button variant={reviewing && !access?.permissions.length ? "destructive" : "primary"} loading={save.isPending}
            disabled={!payload || save.isPending || (reviewing && !!role && (!affected.isSuccess || affected.isFetching))}
            onClick={() => {
              if (access && !reviewing) setReviewing(true);
              else if (payload) save.mutate(payload);
            }}>
            {t(reviewing ? "ruleConfirm" : access ? "ruleReview" : "save")}
          </Button>
        </DialogFooter>
      </Dialog>
    </Dialog.Root>
  );
}
