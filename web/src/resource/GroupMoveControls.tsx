import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Button } from "@cloudflare/kumo/components/button";
import { Checkbox } from "@cloudflare/kumo/components/checkbox";
import { Dialog } from "@cloudflare/kumo/components/dialog";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { DialogBody, DialogFooter, DialogHeader, dialogPanelClass } from "../components/DialogLayout";
import { GroupSelect } from "../components/GroupSelect";
import { apiPost } from "../lib/api";
import { changePageSelection } from "../lib/pageSelection";
import { batchLimit, groupMember, groupMovePayload, type GroupKind, type GroupMember } from "./groupMove";

export function useGroupMove(resource: string, rows: Record<string, unknown>[], disabled: boolean) {
  const { t } = useTranslation();
  const [selected, setSelected] = useState<GroupMember[]>([]);
  const [open, setOpen] = useState(false);
  if (resource !== "users" && resource !== "peers") return null;

  const members = rows.map((row) => groupMember(resource, row));
  const eligible = members.filter((member) => member !== null);
  const ids = new Set(selected.map((member) => member.id));
  const remaining = eligible.filter((member) => !ids.has(member.id)).length;
  const pageExceedsLimit = selected.length + remaining > batchLimit;
  const change = (members: GroupMember[], checked: boolean) =>
    setSelected((previous) => changePageSelection(previous, members, checked, batchLimit));
  const close = (clear: boolean) => {
    if (clear) setSelected([]);
    setOpen(false);
  };

  return {
    selectedCount: selected.length,
    clearSelection: () => close(true),
    controls: (
      <div className="group-selection mb-3 flex flex-wrap items-center gap-3" data-selected={selected.length > 0}>
        <Checkbox checked={eligible.length > 0 && !remaining} label={t("moveSelectPage")}
          disabled={disabled || !eligible.length || pageExceedsLimit}
          onCheckedChange={(checked) => change(eligible, checked)} />
        <span className="mr-auto text-sm text-kumo-subtle" role="status">
          {t("moveSelected", { count: selected.length, limit: batchLimit })}
        </span>
        {selected.length > 0 && (
          <Button variant="ghost" size="sm" onClick={() => setSelected([])}>{t("roleClearSelection")}</Button>
        )}
        <Button variant="secondary" disabled={!selected.length || disabled} onClick={() => setOpen(true)}>
          {t("moveGroup")}
        </Button>
        {pageExceedsLimit && <p className="w-full text-xs text-kumo-subtle">{t("movePageExceedsLimit")}</p>}
        {resource === "users" && eligible.length !== rows.length && (
          <p className="w-full text-xs text-kumo-subtle">{t("moveUsersProtected")}</p>
        )}
        {open && <MoveDialog kind={resource} selected={selected} close={close}
          remove={(member) => change([member], false)} />}
      </div>
    ),
    checkbox(index: number) {
      const member = members[index];
      const checked = Boolean(member && ids.has(member.id));
      const name = member?.label || String(rows[index]?.username || rows[index]?.id || "");
      return (
        <Checkbox checked={checked} aria-label={`${t("moveSelect")} · ${name}`}
          disabled={disabled || !member || (!checked && selected.length >= batchLimit)}
          onCheckedChange={(next) => { if (member) change([member], next); }} />
      );
    },
  };
}

function MoveDialog({ kind, selected, close, remove }: {
  kind: GroupKind;
  selected: GroupMember[];
  close: (clear: boolean) => void;
  remove: (member: GroupMember) => void;
}) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const toast = useKumoToastManager();
  const [target, setTarget] = useState({ value: "", label: "" });
  const devices = kind === "peers";
  const payload = groupMovePayload(selected, target.value);
  const count = payload ? selected.filter((member) => member.group_id !== payload.group_id).length : 0;
  const reload = () => {
    close(true);
    void qc.invalidateQueries({ queryKey: [kind] });
    if (devices) void qc.invalidateQueries({ queryKey: ["overview"] });
    void qc.invalidateQueries({ queryKey: ["connection-preview"] });
  };
  const save = useMutation({
    mutationFn: () => {
      if (!payload) throw new Error(t("moveChoose"));
      return apiPost<{ updated: number }>(`/api/admin/${devices ? "peer" : "user"}/batch-group`, payload);
    },
    onSuccess: ({ updated }) => {
      toast.add({ title: t("moveDone", { count: updated, skipped: selected.length - updated }), variant: "success" });
      reload();
    },
  });
  return (
    <Dialog.Root open onOpenChange={(value) => { if (!value && !save.isPending) close(false); }}>
      <Dialog className={dialogPanelClass}>
        <DialogHeader title={t("moveGroup")} description={t(devices ? "moveDeviceWarning" : "moveWarning")} />
        <DialogBody>
          <fieldset disabled={save.isPending} className="grid min-w-0 gap-3">
            <GroupSelect destination device={devices} value={target.value}
              onChange={(value, label) => { save.reset(); setTarget({ value, label: label ?? "" }); }} />
            {target.value && <p role="status" className="text-sm font-medium">
              {t("moveReview", { count, skipped: selected.length - count })}
            </p>}
            <ul className="divide-y divide-kumo-line text-sm">
              {selected.map((member) => (
                <li key={member.id} className="flex min-w-0 items-center justify-between gap-2 py-2">
                  <div className="min-w-0 [overflow-wrap:anywhere]">
                    <p className="font-medium">{member.label} · #{member.id}</p>
                    <p className="text-kumo-subtle">
                      {member.group_id
                        ? [member.group_name, `#${member.group_id}`].filter(Boolean).join(" · ")
                        : t("groupUnassigned")}
                      {target.value && <span className="font-medium text-kumo-default"> → {target.label}</span>}
                    </p>
                  </div>
                  <Button type="button" variant="ghost" aria-label={t("roleDeselect", { name: member.label })}
                    onClick={() => { save.reset(); if (selected.length === 1) close(true); else remove(member); }}>×</Button>
                </li>
              ))}
            </ul>
          </fieldset>
        </DialogBody>
        <DialogFooter error={save.error?.message}>
          {save.error && <Button variant="secondary" onClick={reload}>{t("moveRefresh")}</Button>}
          <Button variant="secondary" onClick={() => close(false)} disabled={save.isPending}>{t("cancel")}</Button>
          <Button onClick={() => save.mutate()} disabled={!payload || save.isPending} loading={save.isPending}>
            {t("moveConfirm", { count })}
          </Button>
        </DialogFooter>
      </Dialog>
    </Dialog.Root>
  );
}
