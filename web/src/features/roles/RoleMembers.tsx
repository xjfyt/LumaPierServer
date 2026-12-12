import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@cloudflare/kumo/components/button";
import { Checkbox } from "@cloudflare/kumo/components/checkbox";
import { Dialog } from "@cloudflare/kumo/components/dialog";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { DialogBody, DialogFooter, DialogHeader, dialogPanelClass } from "../../components/DialogLayout";
import { TableState } from "../../components/TableState";
import { apiGet, apiPost, http } from "../../lib/api";
import { getAuthSessionId } from "../../lib/auth";
import { roleMemberPath, roleMembersPayload, type NamedRole, type RoleKind, type RolePage } from "./model";
import { pageSize, roleError, RolePager, RoleSearch } from "./RoleControls";
import { checkControlRole } from "./controlApi";
import { restrictionLabels, validControlRole, type ControlMode } from "./controlPolicy";

interface DirectoryEntry {
  id: number;
  username: string;
  nickname?: string;
  is_admin?: boolean;
}

interface Member {
  guid: string;
  name: string;
  display_name?: string;
  is_admin?: boolean;
}

async function candidates(page: number, username: string, signal: AbortSignal): Promise<RolePage<Member>> {
  const result = await apiGet<{ total: number; list: DirectoryEntry[] }>("/api/admin/user/list", {
    page, page_size: pageSize, username: username || undefined,
  }, signal);

  return {
    total: result.total,
    data: result.list.map((item) => ({
      guid: String(item.id), name: item.username, display_name: item.nickname, is_admin: item.is_admin,
    })),
  };
}

export function RoleMembers({ kind, role, mode, onClose }: {
  kind: RoleKind;
  role: NamedRole;
  mode?: ControlMode;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const toast = useKumoToastManager();
  const [assign, setAssign] = useState(false);
  const [page, setPage] = useState(1);
  const [name, setName] = useState("");
  const [selected, setSelected] = useState<Member[]>([]);
  const [reviewing, setReviewing] = useState(false);
  const path = roleMemberPath(kind, role.guid);
  const baseKey = ["role-members", getAuthSessionId(), path];
  const members = useQuery({
    queryKey: [...baseKey, assign, page, name],
    queryFn: ({ signal }) => assign
      ? candidates(page, name, signal)
      : apiGet<RolePage<Member>>(path, { current: page, pageSize, name: name || undefined }, signal),
  });

  const change = useMutation({
    mutationFn: async () => {
      if (kind === "control") await checkControlRole(role, mode);
      const data = roleMembersPayload(kind, selected.map((member) => member.guid));
      if (assign) await apiPost(path, data);
      else await http.delete(path, { data });
    },
    onSuccess: () => {
      toast.add({ title: t("operationSuccess"), variant: "success" });
      void qc.invalidateQueries({ queryKey: baseKey });
      if (assign) switchMode(false);
      else {
        setSelected([]);
        setReviewing(false);
        const remaining = Math.max(0, (members.data?.total ?? 0) - selected.length);
        setPage(Math.max(1, Math.min(page, Math.ceil(remaining / pageSize))));
      }
    },
  });

  const switchMode = (next: boolean) => {
    setAssign(next);
    setName("");
    setPage(1);
    setSelected([]);
    setReviewing(false);
    change.reset();
  };

  const action = t(assign ? "roleAssign" : "roleRemove");

  return (
    <Dialog.Root open onOpenChange={(open) => { if (!open && !change.isPending) onClose(); }}>
      <Dialog className={dialogPanelClass}>
        <DialogHeader title={t("roleMembers")} description={<span className="[overflow-wrap:anywhere]">{role.name}</span>} />
        <DialogBody>
          <div className="grid gap-3">
            <div role="group" aria-label={t("roleMembers")} className="flex flex-wrap gap-2">
              <Button variant={assign ? "secondary" : "primary"} disabled={change.isPending} aria-pressed={!assign}
                onClick={() => { if (assign) switchMode(false); }}>{t("roleCurrent")}</Button>
              <Button variant={assign ? "primary" : "secondary"} disabled={change.isPending} aria-pressed={assign}
                onClick={() => { if (!assign) switchMode(true); }}>{t("roleAssign")}</Button>
            </div>
            <p className="text-xs leading-5 text-kumo-subtle">{t(assign ? "roleMembershipHint" : "roleRemoveHint")}</p>
            {kind === "control" && validControlRole(role, mode) && (
              <div className="space-y-1 rounded-lg border border-kumo-line p-3 text-xs leading-5 [overflow-wrap:anywhere]">
                <p className="font-medium">{t(role.status === 1 ? "enabled" : "disabled")} · {restrictionLabels(role.info, t)}</p>
                <p>{t(role.status === 0 ? "controlInactive" : "controlRolesHint")}</p>
                {assign && <p>{t("controlUnique")}</p>}
              </div>
            )}
            {selected.length > 0 && (
              <div className="min-w-0 space-y-2 rounded-md bg-kumo-recessed p-3 text-sm">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="font-semibold">{reviewing ? t("ruleReview") : t("roleSelected", { count: selected.length })}</h3>
                  {!reviewing && (
                    <Button size="sm" variant="ghost" disabled={change.isPending} onClick={() => { change.reset(); setSelected([]); }}>
                      {t("roleClearSelection")}
                    </Button>
                  )}
                </div>
                {reviewing && (
                  <p className="leading-5 [overflow-wrap:anywhere]">
                    {t(assign ? "roleAssignReview" : "roleRemoveReview", { count: selected.length, name: role.name })}
                  </p>
                )}
                <ul className="flex max-h-48 flex-wrap gap-1.5 overflow-y-auto">
                  {selected.map((member) => (
                    <li className="max-w-full rounded border border-kumo-line bg-kumo-base px-2 py-1 text-xs [overflow-wrap:anywhere]" key={member.guid}>
                      {member.name} · #{member.guid}
                      {!reviewing && (
                        <button type="button" className="ml-2 px-1 text-kumo-subtle hover:text-kumo-danger" disabled={change.isPending}
                          aria-label={t("roleDeselect", { name: member.name })}
                          onClick={() => { change.reset(); setSelected(selected.filter((item) => item.guid !== member.guid)); }}>×</button>
                      )}
                    </li>
                  ))}
                </ul>
              </div>
            )}
            <div hidden={reviewing} className="space-y-3">
              <RoleSearch key={String(assign)} label={t("username")} onSearch={(term) => { setName(term); setPage(1); }} />
              {members.isPending && <TableState tone="loading">{t("loading")}</TableState>}
              {members.error && <TableState tone="error">{roleError(members.error, t, kind)}</TableState>}
              {members.data && (
                <>
                  {members.data.data.length === 0 && <TableState tone="empty">{t(name ? "noMatchingRecords" : "noData")}</TableState>}
                  <ul className="divide-y divide-kumo-line">
                    {members.data.data.map((member) => (
                      <li key={member.guid} className="flex min-w-0 flex-wrap items-center gap-2 py-2 text-sm [overflow-wrap:anywhere]">
                        <Checkbox checked={selected.some((item) => item.guid === member.guid)} label={member.name}
                          disabled={change.isPending || (assign && kind === "admin" && member.is_admin)}
                          onCheckedChange={(checked) => {
                            change.reset();
                            setSelected(checked ? [...selected, member] : selected.filter((item) => item.guid !== member.guid));
                          }} />
                        <span className="text-xs text-kumo-subtle">
                          {member.display_name && `${member.display_name} · `}#{member.guid} {member.is_admin && t("isAdmin")}
                        </span>
                      </li>
                    ))}
                  </ul>
                  <RolePager page={page} total={members.data.total} setPage={setPage} />
                </>
              )}
            </div>
          </div>
        </DialogBody>
        <DialogFooter error={roleError(change.error, t, kind)}>
          <span className="mr-auto self-center text-xs text-kumo-subtle">{t("roleSelected", { count: selected.length })}</span>
          <Button variant="secondary" disabled={change.isPending} onClick={() => {
            if (reviewing) { change.reset(); setReviewing(false); }
            else onClose();
          }}>{t(reviewing ? "ruleEditAgain" : "close")}</Button>
          <Button variant={assign ? "primary" : "destructive"} disabled={!selected.length || members.isError || change.isPending || (kind === "control" && !validControlRole(role, mode))}
            loading={change.isPending} onClick={() => {
              if (selected.length > 1 && !reviewing) setReviewing(true);
              else change.mutate();
            }}>{selected.length > 1 && !reviewing ? t("ruleReview") : action}</Button>
        </DialogFooter>
      </Dialog>
    </Dialog.Root>
  );
}
