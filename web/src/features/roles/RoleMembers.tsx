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

export function RoleMembers({ kind, role, onClose }: {
  kind: RoleKind;
  role: NamedRole;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const toast = useKumoToastManager();
  const [assign, setAssign] = useState(false);
  const [page, setPage] = useState(1);
  const [name, setName] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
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
      const data = roleMembersPayload(kind, selected);
      if (assign) await apiPost(path, data);
      else await http.delete(path, { data });
    },
    onSuccess: () => {
      toast.add({ title: t("operationSuccess"), variant: "success" });
      void qc.invalidateQueries({ queryKey: baseKey });
      if (assign) switchMode(false);
      else {
        setSelected([]);
        if (page > 1 && members.data?.data.length === selected.length) setPage(page - 1);
      }
    },
  });

  const switchMode = (next: boolean) => {
    setAssign(next);
    setName("");
    setPage(1);
    setSelected([]);
    change.reset();
  };

  const action = t(assign ? "roleAssign" : "roleRemove");

  return (
    <Dialog.Root open onOpenChange={(open) => { if (!open && !change.isPending) onClose(); }}>
      <Dialog className={dialogPanelClass}>
        <DialogHeader title={t("roleMembers")} description={role.name} />
        <DialogBody>
          <div className="grid gap-3">
            <div role="group" aria-label={t("roleMembers")} className="flex flex-wrap gap-2">
              <Button variant={assign ? "secondary" : "primary"} disabled={change.isPending} aria-pressed={!assign}
                onClick={() => { if (assign) switchMode(false); }}>{t("roleCurrent")}</Button>
              <Button variant={assign ? "primary" : "secondary"} disabled={change.isPending} aria-pressed={assign}
                onClick={() => { if (!assign) switchMode(true); }}>{t("roleAssign")}</Button>
            </div>
            <p className="text-xs leading-5 text-kumo-subtle">{t(assign ? "roleMembershipHint" : "roleRemoveHint")}</p>
            <RoleSearch key={String(assign)} label={t("username")} onSearch={(term) => {
              setName(term);
              setPage(1);
              setSelected([]);
            }} />
            {members.isPending && <TableState tone="loading">{t("loading")}</TableState>}
            {members.error && <TableState tone="error">{roleError(members.error, t)}</TableState>}
            {members.data && (
              <>
                {members.data.data.length === 0 && <TableState tone="empty">{t(name ? "noMatchingRecords" : "noData")}</TableState>}
                <ul className="divide-y divide-kumo-line">
                  {members.data.data.map((member) => (
                    <li key={member.guid} className="flex min-w-0 flex-wrap items-center gap-2 py-2 text-sm [overflow-wrap:anywhere]">
                      <Checkbox checked={selected.includes(member.guid)} label={member.name}
                        disabled={change.isPending || (assign && kind === "admin" && member.is_admin)}
                        onCheckedChange={(checked) => setSelected(checked
                          ? [...selected, member.guid]
                          : selected.filter((value) => value !== member.guid))} />
                      <span className="text-xs text-kumo-subtle">
                        {member.display_name && `${member.display_name} · `}#{member.guid} {member.is_admin && t("isAdmin")}
                      </span>
                    </li>
                  ))}
                </ul>
                <RolePager page={page} total={members.data.total} setPage={(next) => { setPage(next); setSelected([]); }} />
              </>
            )}
          </div>
        </DialogBody>
        <DialogFooter error={roleError(change.error, t)}>
          <span className="mr-auto self-center text-xs text-kumo-subtle">{t("roleSelected", { count: selected.length })}</span>
          <Button variant="secondary" disabled={change.isPending} onClick={onClose}>{t("close")}</Button>
          <Button variant={assign ? "primary" : "destructive"} disabled={!selected.length || members.isError}
            loading={change.isPending} onClick={() => change.mutate()}>{action}</Button>
        </DialogFooter>
      </Dialog>
    </Dialog.Root>
  );
}
