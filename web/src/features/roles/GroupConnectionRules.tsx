import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@cloudflare/kumo/components/button";
import { Checkbox } from "@cloudflare/kumo/components/checkbox";
import { Dialog } from "@cloudflare/kumo/components/dialog";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { ArrowDownLeft, ArrowUpRight, X } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import { DialogBody, DialogFooter, DialogHeader, resourceFormDialogPanelClass } from "../../components/DialogLayout";
import { TableState } from "../../components/TableState";
import { apiGet, apiPut } from "../../lib/api";
import { getAuthSessionId } from "../../lib/auth";
import {
  hasRule, ruleChanges, ruleReview, setRule, type ConnectionRules, type RuleSubject, type Rule, type RuleDirection, type RuleType,
} from "./connectionRules";
import { ConnectionPreview } from "./ConnectionPreview";
import { pageSize, RolePager, RoleSearch } from "./RoleControls";

const directory = {
  0: { path: "/api/admin/group/list", label: "ruleUserGroup" },
  1: { path: "/api/admin/device_group/list", label: "targetDeviceGroup" },
  2: { path: "/api/admin/user/list", label: "targetUser" },
} as const;

function RuleDirectory({ incoming, selected, self, change }: {
  incoming: boolean;
  selected: Rule[];
  self?: string;
  change: (item: Rule, checked: boolean) => void;
}) {
  const { t } = useTranslation();
  const allowed: RuleType[] = incoming ? [0, 2] : [0, 1];
  const [type, setType] = useState<RuleType>(incoming ? 0 : 1);
  const [page, setPage] = useState(1);
  const [username, setUsername] = useState("");
  const options = useQuery({
    queryKey: ["rule-directory", getAuthSessionId(), type, page, username],
    queryFn: ({ signal }) => apiGet<{
      total: number;
      list: { id: number; name?: string; username?: string }[];
    }>(directory[type].path, { page, page_size: pageSize, username: username || undefined }, signal),
  });

  return (
    <div className="min-w-0 space-y-3 rounded-lg border border-kumo-line p-3">
      <div className="flex flex-wrap items-center gap-3">
        <select className="min-h-9 rounded-lg border border-kumo-line bg-kumo-base px-3 text-sm" aria-label={t("ruleDirectory")}
          value={type} onChange={(event) => { setType(Number(event.target.value) as RuleType); setPage(1); setUsername(""); }}>
          {allowed.map((value) => <option key={value} value={value}>{t(directory[value].label)}</option>)}
        </select>
        {type === 2 && <RoleSearch label={t("username")} onSearch={(term) => { setUsername(term); setPage(1); }} />}
      </div>
      {options.isPending && <TableState tone="loading">{t("loading")}</TableState>}
      {options.error && <TableState tone="error">{options.error.message}</TableState>}
      {options.data && (
        <>
          <div className="grid gap-3 [overflow-wrap:anywhere] sm:grid-cols-2">
            {options.data.list.map((entry) => {
              const name = (type === 2 ? entry.username : entry.name) ?? "";
              const rule = { type, name };
              return (
                <Checkbox key={entry.id} label={name} checked={hasRule(selected, rule)}
                  disabled={!name || (type === 0 && name === self)}
                  onCheckedChange={(checked) => change(rule, checked)} />
              );
            })}
          </div>
          <RolePager page={page} total={options.data.total} setPage={setPage} />
        </>
      )}
    </div>
  );
}

function ConnectionRulesForm({ initial, kind, name, path, close }: {
  initial: ConnectionRules;
  kind: RuleSubject;
  name: string;
  path: string;
  close: () => void;
}) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const toast = useKumoToastManager();
  const [direction, setDirection] = useState<RuleDirection>(kind === 2 ? "allowed_outgoings" : "allowed_incomings");
  const [reviewing, setReviewing] = useState(false);
  const [draft, setDraft] = useState(initial);
  const self = kind === 0 ? name : undefined;
  const incoming = direction === "allowed_incomings";
  const selected = draft[direction];
  const changes = ruleChanges(initial, draft, kind);
  const review = ruleReview(initial, changes);
  const removesAccess = review.some((change) => change.removed.length > 0);
  const save = useMutation({
    mutationFn: () => apiPut<ConnectionRules>(path, changes),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["group-connection-rules"] });
      void qc.invalidateQueries({ queryKey: ["/api/admin/connection-grants"] });
      void qc.invalidateQueries({ queryKey: ["connection-preview"] });
      toast.add({ title: t("operationSuccess"), variant: "success" });
      close();
    },
  });
  const change = (rule: Rule, checked: boolean) => setDraft(setRule(draft, direction, rule, checked, self));

  return (
    <>
      <DialogBody>
        <div className="grid min-w-0 gap-4 text-sm">
          {kind === 2 && !reviewing && (
            <details className="rounded-lg border border-kumo-line p-3">
              <summary className="cursor-pointer font-medium text-kumo-link">{t("connectionGrantPreview")}</summary>
              <div className="mt-2"><ConnectionPreview username={name} /></div>
            </details>
          )}
          {kind === 0 && !reviewing && (
            <Checkbox label={t("groupSelfAccess")} checked={hasRule(selected, { type: 0, name })}
              onCheckedChange={(checked) => change({ type: 0, name }, checked)} />
          )}
          {kind === 0 && !reviewing && (
            <div className="flex flex-wrap gap-2" role="group" aria-label={t("groupConnectionRules")}>
              <Button variant={incoming ? "primary" : "secondary"} aria-pressed={incoming} onClick={() => setDirection("allowed_incomings")}>
                <ArrowDownLeft size={16} aria-hidden />{t("groupIncoming")} ({draft.allowed_incomings.length})
              </Button>
              <Button variant={!incoming ? "primary" : "secondary"} aria-pressed={!incoming} onClick={() => setDirection("allowed_outgoings")}>
                <ArrowUpRight size={16} aria-hidden />{t("groupOutgoing")} ({draft.allowed_outgoings.length})
              </Button>
            </div>
          )}
          {!reviewing && (
            <>
              <p className="leading-6 [overflow-wrap:anywhere]">{t(kind === 2 ? "userOutgoingHint" : incoming ? "groupIncomingHint" : "groupOutgoingHint", { name })}</p>
              <RuleDirectory key={direction} incoming={incoming} selected={selected} self={self} change={change} />
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-xs text-kumo-subtle">{t("ruleSelected", { count: selected.length })}</span>
                {selected.map((item) => (
                  <button type="button" key={`${item.type}-${item.name}`}
                    className="inline-flex max-w-full items-center gap-2 rounded-md border border-kumo-line bg-kumo-tint px-2 py-1 text-xs hover:text-kumo-danger"
                    aria-label={t("connectionGrantRevokeLabel", { name: item.name })} onClick={() => change(item, false)}>
                    <span className="truncate">{t(directory[item.type].label)} · {item.name}</span><X size={14} aria-hidden />
                  </button>
                ))}
              </div>
            </>
          )}
          {review.length > 0 && (
            <div className="space-y-2 rounded-lg bg-kumo-recessed p-3 [overflow-wrap:anywhere]" aria-live="polite">
              <h3 className="font-semibold">{t("ruleReview")}</h3>
              {review.map(({ direction, added, removed }) => (
                <div key={direction} className="space-y-1">
                  <p className="text-xs font-medium text-kumo-subtle">{t(direction === "allowed_incomings" ? "groupIncoming" : "groupOutgoing")}</p>
                  {([["ruleAdd", added], ["ruleRemove", removed]] as const).map(([label, rules]) => rules.length > 0 && (
                    <div key={label} className="flex flex-wrap items-center gap-2">
                      <span className={label === "ruleRemove" ? "text-kumo-danger" : "text-kumo-success"}>{t(label, { count: rules.length })}</span>
                      {rules.map((rule) => (
                        <span key={`${rule.type}-${rule.name}`} className="rounded-md border border-kumo-line bg-kumo-base px-2 py-1 text-xs">
                          {t(directory[rule.type].label)} · {rule.name}
                        </span>
                      ))}
                    </div>
                  ))}
                </div>
              ))}
              {removesAccess && <p className="text-xs leading-5 text-kumo-subtle">{t("ruleRevokeHint")}</p>}
            </div>
          )}
          {Object.values(changes).some((entries) => entries.length === 0) && (
            <p role="status" className="text-sm text-kumo-warning">{t("ruleClearWarning")}</p>
          )}
        </div>
      </DialogBody>
      <DialogFooter error={save.error?.message}>
        <Button variant="secondary" disabled={save.isPending} onClick={() => {
          if (reviewing) { save.reset(); setReviewing(false); }
          else close();
        }}>{t(reviewing ? "ruleEditAgain" : "cancel")}</Button>
        <Button variant={reviewing ? "destructive" : "primary"} disabled={!review.length || save.isPending} loading={save.isPending} onClick={() => {
          if (removesAccess && !reviewing) setReviewing(true);
          else save.mutate();
        }}>
          {t(reviewing ? "ruleConfirm" : removesAccess ? "ruleReview" : "save")}
        </Button>
      </DialogFooter>
    </>
  );
}

export function GroupConnectionRules({ kind, id, name }: { kind: RuleSubject; id: number; name: string }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const path = `/api/admin/connection-rules/${kind}/${id}`;
  const rules = useQuery({
    queryKey: ["group-connection-rules", getAuthSessionId(), path],
    queryFn: ({ signal }) => apiGet<ConnectionRules>(path, undefined, signal),
    enabled: open,
    refetchOnWindowFocus: false,
  });
  const close = () => setOpen(false);
  return (
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Button variant="ghost" size="sm" disabled={!id} onClick={() => setOpen(true)}>{t("groupConnectionRules")}</Button>
      {open && (
        <Dialog className={resourceFormDialogPanelClass}>
          <DialogHeader title={`${t("groupConnectionRules")} · ${name}`} description={t("groupRulesHint")} />
          {rules.isFetching ? <TableState tone="loading">{t("loading")}</TableState> : rules.error || !rules.data ? (
            <>
              <TableState tone="error">{rules.error?.message || t("operationFailed")}</TableState>
              <DialogFooter>
                <Button variant="secondary" onClick={close}>{t("close")}</Button>
                <Button variant="primary" onClick={() => void rules.refetch()}>{t("retryLoad")}</Button>
              </DialogFooter>
            </>
          ) : (
            <ConnectionRulesForm initial={rules.data} kind={kind} name={name} path={path} close={close} />
          )}
        </Dialog>
      )}
    </Dialog.Root>
  );
}
