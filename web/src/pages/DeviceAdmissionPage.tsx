import { useState } from "react";
import { useSearchParams } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Info } from "@phosphor-icons/react";
import { Badge } from "@cloudflare/kumo/components/badge";
import { Banner } from "@cloudflare/kumo/components/banner";
import { Button, LinkButton } from "@cloudflare/kumo/components/button";
import { Input } from "@cloudflare/kumo/components/input";
import { LayerDialog } from "@cloudflare/kumo/components/layer-dialog";
import { Switch } from "@cloudflare/kumo/components/switch";
import { Table } from "@cloudflare/kumo/components/table";
import { Dialog } from "@cloudflare/kumo/components/dialog";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { TableState } from "../components/TableState";
import { TableScrollRegion } from "../components/TableScrollRegion";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { DialogBody, DialogFooter, DialogHeader, dialogPanelClass, resourceFormDialogPanelClass } from "../components/DialogLayout";
import { apiGet, apiPost, apiPut } from "../lib/api";
import { ConnectionGrantsPanel } from "./ConnectionGrantsPanel";
import { EnrollmentPanel } from "../features/enrollment/EnrollmentPanel";
import { formatDateTime } from "../lib/dateFormat";
import { getAuthSessionId } from "../lib/auth";
import { ControlSummary } from "../features/roles/ControlSummary";
import { ControlFields } from "../features/roles/ControlFields";
import { changedControls, userControls, saveUserControls, type UserControls } from "../features/roles/controlApi";
import { sameControls, type ControlRestrictions } from "../features/roles/controlPolicy";
import { roleError } from "../features/roles/RoleControls";
import { admissionLabels, admissionQuery, admissionStatusMatches, type AdmissionStatus } from "./admissionFilters";

interface AdmissionSettings {
  require_deployment: boolean;
  paired_token_configured: boolean;
  hbbs_connected: boolean;
}

interface DeviceReview {
  device_id: string;
  fingerprint: string;
  status: AdmissionStatus;
  updated_at: string;
}

const admissionKey = ["device-admission"];
const base = "/api/admin/device-admission";
const deploymentCommand = 'rustdesk --deploy --token "DEPLOYMENT_TOKEN"';

function AdmissionHelp() {
  const { t } = useTranslation();
  return (
    <LayerDialog>
      <LayerDialog.Trigger render={<Button shape="square" className="max-sm:size-11" variant="ghost" aria-label={t("admissionHelp")} />}>
        <Info size={20} aria-hidden />
      </LayerDialog.Trigger>
      <LayerDialog.Content size="lg" closeLabel={t("close")}>
        <LayerDialog.Title>{t("admissionHelp")}</LayerDialog.Title>
        <LayerDialog.Description>{t("requireDeviceDeploymentHint")}</LayerDialog.Description>
        <LayerDialog.Body>
          <div className="grid gap-5 text-sm leading-6 [overflow-wrap:anywhere]">
            <section>
              <h3 className="mb-2 font-semibold">{t("admissionHelpServer")}</h3>
              <ol className="list-decimal space-y-2 pl-5 marker:text-kumo-subtle">
                <li>{t("admissionHelpPair", { token: "RUSTDESK_API_SECURITY_HBBS_ADMISSION_TOKEN" })}</li>
                <li>{t("admissionHelpApi", { address: "RUSTDESK_API_RUSTDESK_API_SERVER" })}</li>
                <li>{t("admissionHelpEnable")}</li>
              </ol>
            </section>
            <section className="border-t border-kumo-line pt-4">
              <h3 className="mb-2 font-semibold">{t("admissionHelpClient")}</h3>
              <ol className="list-decimal space-y-2 pl-5 marker:text-kumo-subtle">
                <li>{t("admissionHelpNetwork")}</li>
                <li>{t("admissionHelpManual")}</li>
                <li>
                  {t("admissionHelpToken")}
                  <code className="my-2 block whitespace-normal break-words rounded-md bg-kumo-recessed px-3 py-2">{deploymentCommand}</code>
                  {t("admissionHelpAndroid")}
                </li>
              </ol>
            </section>
            <p className="rounded-md bg-kumo-recessed px-3 py-2 text-kumo-subtle">{t("admissionHelpLimits")}</p>
          </div>
        </LayerDialog.Body>
      </LayerDialog.Content>
    </LayerDialog>
  );
}

export function DeviceAdmissionPage() {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const toasts = useKumoToastManager();
  const [search, setSearch] = useState("");
  const [page, setPage] = useState(1);
  const [params, setParams] = useSearchParams();
  const query = admissionQuery(params, search, page);
  const session = getAuthSessionId();
  const changeStatus = (value: string) => {
    const next = new URLSearchParams(params);
    if (value) next.set("status", value);
    else next.delete("status");
    setPage(1);
    setParams(next, { replace: true });
  };
  const [enable, setEnable] = useState<boolean | null>(null);
  const [review, setReview] = useState<{ device: DeviceReview; approved: boolean }>();
  const settings = useQuery({
    queryKey: [...admissionKey, "settings", session],
    queryFn: () => apiGet<AdmissionSettings>(`${base}/settings`),
    refetchInterval: 5_000,
  });
  const devices = useQuery({
    queryKey: [...admissionKey, "devices", session, query],
    queryFn: ({ signal }) => apiGet<{ list: DeviceReview[]; total: number; status?: string }>(`${base}/list`, query, signal),
    refetchInterval: 15_000,
  });
  const unsupported = devices.data && !admissionStatusMatches(query.status, devices.data);
  const results = unsupported ? undefined : devices.data;
  const saveSetting = useMutation({
    mutationFn: (value: boolean) => apiPut(`${base}/settings`, { require_deployment: value }),
    onSuccess: () => {
      setEnable(null);
      void qc.invalidateQueries({ queryKey: admissionKey });
      toasts.add({ title: t("operationSuccess"), variant: "success" });
    },
  });
  const submitReview = useMutation({
    mutationFn: ({ device, approved }: NonNullable<typeof review>) => apiPost(`${base}/review`, {
      device_id: device.device_id,
      fingerprint: device.fingerprint,
      approved,
    }),
    onSuccess: () => {
      setReview(undefined);
      if (query.status && page > 1 && results?.list.length === 1) setPage(page - 1);
      void qc.invalidateQueries({ queryKey: admissionKey });
      void qc.invalidateQueries({ queryKey: ["overview", session] });
      toasts.add({ title: t("operationSuccess"), variant: "success" });
    },
  });

  return (
    <div className="mx-auto grid max-w-[96rem] gap-5">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-2">
          <h1 className="text-2xl font-semibold">{t("deviceAdmission")}</h1>
          <AdmissionHelp />
        </div>
        <LinkButton variant="secondary" href="#/deployment_tokens">
          {t("deploymentTokens")}
        </LinkButton>
      </header>
      <section className="grid gap-3 rounded-lg border border-kumo-line bg-kumo-elevated p-4">
        <Switch
          label={t("requireDeviceDeployment")}
          aria-describedby="device-deployment-hint"
          checked={settings.data?.require_deployment ?? false}
          disabled={(!settings.data?.hbbs_connected && !settings.data?.require_deployment) || saveSetting.isPending}
          onCheckedChange={(value) => { saveSetting.reset(); setEnable(value); }}
        />
        <p id="device-deployment-hint" className="text-sm text-kumo-subtle">{t("requireDeviceDeploymentHint")}</p>
        {settings.data && !settings.data.paired_token_configured && (
          <Banner variant="alert" title={t("admissionPairingRequired")} description={<span className="[overflow-wrap:anywhere]">{t("admissionPairingHint")}</span>} />
        )}
        {settings.data?.paired_token_configured && !settings.data.hbbs_connected && (
          <Banner variant="alert" title={t("admissionPairingWaiting")} description={<span className="[overflow-wrap:anywhere]">{t("admissionPairingHint")}</span>} />
        )}
        {settings.error && <TableState tone="error">{settings.error.message}</TableState>}
      </section>
      <section className="min-w-0 rounded-lg border border-kumo-line bg-kumo-elevated">
        <div className="flex flex-wrap items-end gap-3 p-4">
          <Input label={t("deviceId")} value={search} onChange={(event) => { setSearch(event.target.value); setPage(1); }} />
          <label className="grid min-w-0 gap-1.5 text-sm font-medium">
            {t("status")}
            <select value={query.status ?? ""} className="min-h-9 rounded-lg border border-kumo-line bg-kumo-base px-2 text-sm"
              onChange={(event) => changeStatus(event.target.value)}>
              <option value="">{t("all")}</option>
              {Object.entries(admissionLabels).map(([value, key]) => <option key={value} value={value}>{t(key)}</option>)}
            </select>
          </label>
          {(query.status || search) && <Button variant="ghost"
            onClick={() => { setSearch(""); changeStatus(""); }}>{t("clearFilters")}</Button>}
          <Button variant="secondary" className="ml-auto" onClick={() => void devices.refetch()}>{t("refresh")}</Button>
        </div>
        <TableScrollRegion label={t("deviceAdmission")}>
          <Table className="min-w-max">
            <Table.Header><Table.Row>
              {["deviceId", "admissionFingerprint", "status", "updatedAt", "actions"].map((key) => <Table.Head key={key}>{t(key)}</Table.Head>)}
            </Table.Row></Table.Header>
            <Table.Body>
              {results?.list.map((device) => (
                <Table.Row key={device.device_id}>
                  <Table.Cell>{device.device_id}</Table.Cell>
                  <Table.Cell><code className="text-xs">{device.fingerprint}</code></Table.Cell>
                  <Table.Cell><Badge>{t(admissionLabels[device.status])}</Badge></Table.Cell>
                  <Table.Cell>{formatDateTime(device.updated_at)}</Table.Cell>
                  <Table.Cell>
                    <div className="flex gap-1">
                      {device.status !== "approved" && <Button size="sm" variant="secondary"
                        onClick={() => { submitReview.reset(); setReview({ device, approved: true }); }}>
                        {t("admissionApprove")}
                      </Button>}
                      {device.status !== "revoked" && <Button size="sm" variant="ghost"
                        onClick={() => { submitReview.reset(); setReview({ device, approved: false }); }}>
                        {t("revokeAccess")}
                      </Button>}
                    </div>
                  </Table.Cell>
                </Table.Row>
              ))}
            </Table.Body>
          </Table>
        </TableScrollRegion>
        {devices.isPending && <TableState tone="loading">{t("loading")}</TableState>}
        {devices.error && <TableState tone="error">{devices.error.message}</TableState>}
        {unsupported && <TableState tone="error">{t("admissionFilterUnavailable")}</TableState>}
        {results?.total === 0 && <TableState tone="empty">{t("noData")}</TableState>}
        {results && <div className="flex justify-end gap-2 p-4">
          <Button size="sm" variant="secondary" disabled={page === 1} onClick={() => setPage(page - 1)}>{t("consolePreviousPage")}</Button>
          <Button size="sm" variant="secondary" disabled={page * query.page_size >= results.total} onClick={() => setPage(page + 1)}>{t("consoleNextPage")}</Button>
        </div>}
      </section>
      <EnrollmentPanel />
      <ConnectionGrantsPanel />
      {enable !== null && <ConfirmDialog open title={t("requireDeviceDeployment")}
        description={t(enable ? "admissionEnableDescription" : "admissionDisableDescription")}
        confirmLabel={t("save")} cancelLabel={t("cancel")} loading={saveSetting.isPending}
        error={saveSetting.error?.message} onConfirm={() => saveSetting.mutate(enable)}
        onOpenChange={(open) => { if (!open) setEnable(null); }} />}
      {review && <ConfirmDialog open title={t(review.approved ? "admissionApprove" : "revokeAccess")}
        description={t(review.approved ? "admissionApproveDescription" : "admissionRevokeDescription", { id: review.device.device_id })}
        confirmLabel={t(review.approved ? "admissionApprove" : "revokeAccess")} cancelLabel={t("cancel")}
        error={submitReview.error?.message} loading={submitReview.isPending} onConfirm={() => submitReview.mutate(review)}
        onOpenChange={(open) => { if (!open) setReview(undefined); }} />}
    </div>
  );
}

export function UserControlRoleAction({ userId, username }: { userId: number; username: string }) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState<{ current: UserControls; value: ControlRestrictions }>();
  const roleKey = ["control-role", getAuthSessionId(), userId];
  const url = `/api/admin/user/control-role/${userId}`;
  const role = useQuery({
    queryKey: roleKey,
    queryFn: ({ signal }) => userControls(url, signal),
    enabled: open,
    gcTime: 0,
  });
  const save = useMutation({
    mutationFn: (edit: NonNullable<typeof draft>) => saveUserControls(url, edit.current, edit.value),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: roleKey });
      setOpen(false);
    },
  });
  const current = role.isSuccess && !role.isFetching ? draft?.current ?? role.data : undefined;
  const value = draft?.value ?? current?.personal;
  const changed = draft && !sameControls(draft.value, draft.current.personal);
  const conflict = save.error?.message === changedControls;
  const reload = () => {
    setDraft(undefined);
    save.reset();
    void role.refetch();
  };

  return (
    <Dialog.Root open={open} onOpenChange={(next) => {
      if (save.isPending) return;
      setOpen(next);
      if (next) { setDraft(undefined); save.reset(); }
    }}>
      <Button size="sm" variant="ghost" onClick={() => { setDraft(undefined); save.reset(); setOpen(true); }}>{t("controlRole")}</Button>
      <Dialog size="sm" className={current?.mode === "extended" ? resourceFormDialogPanelClass : dialogPanelClass}>
        <DialogHeader title={t("controlRole")} description={<span className="[overflow-wrap:anywhere]">{username}</span>} />
        <DialogBody>
          {role.isFetching && <TableState tone="loading">{t("loading")}</TableState>}
          {role.error && <TableState tone="error">{roleError(role.error, t, "control")}</TableState>}
          {current && (current.policy
            ? <ControlSummary policy={current.policy} draft={changed ? value : undefined} />
            : <p className="text-sm text-kumo-warning">{t("controlUnavailable")}</p>)}
          {current && value && <div className="mt-4 grid min-w-0 gap-3">
            <ControlFields personal value={value} mode={current.mode}
              inherited={current.policy?.role?.enabled ? current.policy.role.info : undefined}
              disabled={save.isPending || conflict}
              onChange={(next) => { save.reset(); setDraft({ current, value: next }); }} />
            <p className="text-xs leading-5 text-kumo-subtle">{t("controlRolesHint")}</p>
          </div>}
        </DialogBody>
        <DialogFooter error={roleError(save.error, t, "control")}>
          <Button variant="secondary" onClick={() => setOpen(false)} disabled={save.isPending}>{t("cancel")}</Button>
          {role.isError || conflict ? (
            <Button variant="primary" disabled={role.isFetching} onClick={reload}>{t("refresh")}</Button>
          ) : (
            <Button variant="primary" disabled={!current || !changed || save.isPending} loading={save.isPending}
              onClick={() => { if (draft && current) save.mutate(draft); }}>{t("save")}</Button>
          )}
        </DialogFooter>
      </Dialog>
    </Dialog.Root>
  );
}
