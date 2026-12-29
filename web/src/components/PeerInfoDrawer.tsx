import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { createPortal } from "react-dom";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { copyToClipboard } from "../lib/clipboard";
import { CaretDown, CaretRight, CopySimple, X } from "@phosphor-icons/react";
import { Button } from "@cloudflare/kumo/components/button";
import { Table } from "@cloudflare/kumo/components/table";
import { Tooltip } from "@cloudflare/kumo/components/tooltip";
import { useTranslation } from "react-i18next";
import { Link, useOutletContext } from "react-router-dom";
import { apiGet } from "../lib/api";
import { getAuthSessionId } from "../lib/auth";
import { formatDateTime, formatUnixSeconds } from "../lib/dateFormat";
import { devicePresence, type DevicePresence } from "../lib/devicePresence";
import { usePublicAdminConfig } from "../lib/adminTitle";
import { DeviceActivity } from "./DeviceActivity";
import { StrategyDelivery, type StrategyDeliveryStatus } from "./StrategyDelivery";
import { deviceGroupName, DeviceSystemIcon } from "./DeviceSummary";
import { TableState } from "./TableState";
import { DeviceWakeAction } from "./DeviceWakeControl";
import { PeerQuickActions } from "./PeerQuickActions";
import { ConnectionPreview } from "../features/roles/ConnectionPreview";
import { fleetLabels } from "../resource/fleetLabels";
import "./PeerInfoDrawer.css";

const ACTIVE_CONNECTION_PAGE_SIZE = 50;

type PeerInfoScope = "admin" | "my";

interface ActiveConnection {
  id: number;
  conn_id: number;
  peer_id: string;
  uuid: string;
  created_at?: string | null;
  updated_at?: string | null;
}

interface ListResult<T> {
  list: T[];
  total: number;
  page: number;
  page_size: number;
}

function textValue(value: unknown) {
  const text = String(value ?? "").trim();
  return text || "—";
}

function numberValue(value: unknown) {
  const number = Number(value ?? 0);
  return Number.isFinite(number) ? number : 0;
}

function timestampValue(value: string) {
  return value === "0" ? "" : value;
}

function PresenceDot({ online }: { online: boolean }) {
  return (
    <span
      aria-hidden="true"
      className={`size-2.5 shrink-0 rounded-full ${online ? "bg-kumo-success" : "border border-current text-kumo-subtle"}`}
    />
  );
}

function DetailItem({
  label,
  value,
  mono = false,
}: {
  label: string;
  value: unknown;
  mono?: boolean;
}) {
  const text = textValue(value);
  if (text === "—") return null;
  return (
    <div className={mono ? "min-w-0 max-sm:col-span-full" : "min-w-0"}>
      <dt className="text-xs font-medium text-kumo-subtle">{label}</dt>
      <dd
        className={`mt-1 text-sm text-kumo-default [overflow-wrap:anywhere] ${
          mono ? "font-mono text-xs tabular-nums" : ""
        }`}
      >
        {text}
      </dd>
    </div>
  );
}

function StatusPill({ presence }: { presence: DevicePresence }) {
  const { t } = useTranslation();
  return (
    <span className="device-presence" data-presence={presence}>
      {t(presence)}
    </span>
  );
}

export function PeerInfoDrawer({
  row,
  scope,
  compact = false,
  showDot = true,
}: {
  row: Record<string, unknown>;
  scope?: PeerInfoScope;
  compact?: boolean;
  showDot?: boolean;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const close = useCallback(() => setOpen(false), []);
  const peerId = String(row.id ?? "");
  const presence = devicePresence(row.last_online_time, row.as_of);

  return (
    <>
      <Tooltip
        content={t(presence)}
        render={
          <Button
            type="button"
            size="sm"
            variant="ghost"
            className={compact
              ? "-ml-2 h-auto min-h-7 max-w-full justify-start whitespace-normal px-2 text-kumo-link max-sm:min-h-11"
              : "-ml-2 min-h-11 justify-start whitespace-nowrap px-2 text-kumo-link sm:min-h-9"}
            aria-label={t("devicePresenceDetails", { id: peerId, status: t(presence) })}
            aria-haspopup="dialog"
            onClick={() => setOpen(true)}
          />
        }
      >
        {showDot && <PresenceDot online={presence === "online"} />}
        <span className={compact ? "min-w-0 whitespace-normal break-all text-left font-mono tabular-nums" : "font-mono tabular-nums"}>
          {peerId || "—"}
        </span>
        {compact && <CaretRight size={13} aria-hidden className="shrink-0" />}
      </Tooltip>

      {open && createPortal(
        <PeerPanel key={peerId} row={row} scope={scope} onClose={close} />,
        document.body,
      )}
    </>
  );
}

// Mounting the panel only for the selected device keeps the grid free of polling and query observers.
export function PeerPanel({ row, scope, onClose }: {
  row: Record<string, unknown>;
  scope?: PeerInfoScope;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const labels = fleetLabels(i18n.language);
  const toast = useKumoToastManager();
  const [wakeOpen, setWakeOpen] = useState(false);
  const isAdmin = useOutletContext<boolean>() === true;
  const admin = scope === "admin" && isAdmin;
  const panel = useRef<HTMLElement>(null);
  const titleId = useId();
  const zone = usePublicAdminConfig().data?.timezone?.trim() || undefined;
  const peerId = String(row.id ?? "");
  const rowId = typeof row.row_id === "number" ? row.row_id : 0;
  const enrolled = Number.isSafeInteger(rowId) && rowId > 0;
  const presence = devicePresence(row.last_online_time, row.as_of);
  const owner = row.owner_id ?? row.user_id;
  const name = String(row.alias || row.hostname || t("unknownDevice"));
  const heartbeat = timestampValue(formatUnixSeconds(row.last_online_time, zone));

  async function copy() {
    const ok = await copyToClipboard(peerId);
    toast.add({ title: t(ok ? "copied" : "manualCopy"), variant: ok ? "success" : "error" });
  }

  useEffect(() => {
    const previous = document.activeElement;
    panel.current?.focus();
    return () => {
      if (previous instanceof HTMLElement) previous.focus({ preventScroll: true });
    };
  }, []);

  useEffect(() => {
    if (wakeOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      if (event.key === "Escape") onClose();
      if (event.key !== "Tab" || !panel.current) return;
      const items = [...panel.current.querySelectorAll<HTMLElement>(
        "button:enabled, summary, a[href], input:enabled, select:enabled, textarea:enabled, [tabindex='0']",
      )].filter((element) => element.tabIndex >= 0 && element.getClientRects().length);
      const first = items[0];
      const last = items.at(-1);
      if (event.shiftKey && (document.activeElement === first || document.activeElement === panel.current)) {
        event.preventDefault();
        last?.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first?.focus();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose, wakeOpen]);

  return (
    <div className="fixed inset-0 z-50">
      <button type="button" tabIndex={-1} aria-label={t("close")}
        className="peer-overlay absolute inset-0" onClick={onClose} />
      <aside ref={panel} tabIndex={-1} role="dialog" aria-modal="true" aria-labelledby={titleId}
        className="peer-inspector absolute inset-y-0 right-0 flex w-full max-w-xl flex-col border-l border-kumo-line text-kumo-default outline-none">
        <header className="flex shrink-0 items-center gap-3 border-b border-kumo-line bg-kumo-base px-4 py-3 sm:px-5">
          <DeviceSystemIcon os={row.os} tile />
          <div className="min-w-0 flex-1">
            <h2 id={titleId} title={name} className="truncate text-lg font-semibold">
              <span className="sr-only">{t("deviceSnapshot")} · </span>{name}
            </h2>
            {peerId && (
              <Button type="button" variant="ghost" size="sm" onClick={() => void copy()}
                aria-label={t("copy") + " " + t("deviceId") + " " + peerId}
                className="-ml-2 max-w-full text-kumo-link max-sm:min-h-11">
                <span className="truncate font-mono text-xs tabular-nums">{peerId}</span>
                <CopySimple size={14} aria-hidden className="shrink-0" />
              </Button>
            )}
          </div>
          <Button type="button" size="sm" variant="ghost" aria-label={t("close")}
            className="size-11 shrink-0 sm:size-9" onClick={onClose}>
            <X size={18} aria-hidden />
          </Button>
        </header>

        <div className="peer-inspector-body min-h-0 flex-1 space-y-3 overflow-y-auto overscroll-contain p-3 sm:p-5 sm:[scrollbar-gutter:stable]">
          <div className="peer-summary space-y-3">
            <div className="peer-summary-status flex flex-wrap items-center gap-2">
              <StatusPill presence={presence} />
              {(row.status === 1 || row.status === 2) && (
                <span className={`rounded-full bg-kumo-elevated px-2.5 py-1 text-xs font-medium ${row.status === 1 ? "text-kumo-subtle" : "text-kumo-danger"}`}>
                  {t(row.status === 1 ? "enabled" : "disabled")}
                </span>
              )}
              {heartbeat && <span className="peer-heartbeat text-xs tabular-nums text-kumo-subtle">{t("lastHeartbeatAt")} · {heartbeat}</span>}
              {admin && enrolled && (
                <DeviceWakeAction peerId={peerId} rowId={rowId} lastHeartbeat={numberValue(row.last_online_time)}
                  isAdmin={admin} open={wakeOpen} onOpenChange={setWakeOpen} />
              )}
            </div>
            {scope && (scope === "my" || admin) && <PeerQuickActions row={row} scope={scope} details />}
            {admin && peerId && (
              <details className="peer-audit">
                <summary className="flex cursor-pointer items-center justify-between text-sm font-medium">
                  {t("auditRecords")}<CaretDown size={15} aria-hidden />
                </summary>
                <AuditLinks peerId={peerId} />
              </details>
            )}
          </div>

          <section className="rounded-xl border border-kumo-line bg-kumo-base p-3">
            <h3 className="mb-3 text-sm font-semibold">{t("deviceIdentity")}</h3>
            <dl className="grid grid-cols-2 gap-3">
              {admin && owner != null && (
                <DetailItem label={labels.owner} value={owner === 0 ? labels.unassigned :
                  row.owner_name ? row.owner_name + " · #" + owner : "#" + owner} />
              )}
              <DetailItem label={t("targetDeviceGroup")} value={deviceGroupName(row, t)} />
              <DetailItem label={t("hostname")} value={row.hostname} />
              {(admin || scope === "my") && <>
                <DetailItem label={labels.localUser} value={row.username} />
                <DetailItem label={t("ip")} value={row.last_online_ip} mono />
                <DetailItem label={t("uuid")} value={row.uuid} mono />
              </>}
            </dl>
          </section>

          {admin && enrolled && peerId && <DeviceActivity rowId={rowId} peerId={peerId} timeZone={zone} />}

          <section className="rounded-xl border border-kumo-line bg-kumo-base p-3">
            <h3 className="mb-3 text-sm font-semibold">{t("hardwareSystem")}</h3>
            <dl className="grid gap-3 min-[360px]:grid-cols-2">
              <DetailItem label={t("os")} value={row.os} />
              <DetailItem label={t("version")} value={row.version} />
              <DetailItem label={t("cpu")} value={row.cpu} />
              <DetailItem label={t("memory")} value={row.memory} />
              <DetailItem label={t("deviceRecordUpdatedAt")} value={timestampValue(formatDateTime(row.updated_at, zone))} />
              <DetailItem label={t("createdAt")} value={timestampValue(formatDateTime(row.created_at, zone))} />
            </dl>
            <p className="mt-3 text-xs leading-5 text-kumo-subtle">{t("standardClientMetricsHint")}</p>
          </section>

          {admin && peerId && (
            <div className="divide-y divide-kumo-line rounded-xl border border-kumo-line bg-kumo-base">
              <LazyDetails title={t("activeConnections")}>
                <ActiveConnections peerId={peerId} uuid={String(row.uuid ?? "")} timeZone={zone} />
              </LazyDetails>
              {enrolled && (
                <LazyDetails title={t("effectiveStrategy")}>
                  <EffectiveStrategy rowId={rowId} timeZone={zone} />
                </LazyDetails>
              )}
              <LazyDetails title={t("connectionGrantPreview")}>
                <ConnectionPreview deviceId={peerId} />
              </LazyDetails>
            </div>
          )}
        </div>
      </aside>
    </div>
  );
}

function AuditLinks({ peerId }: { peerId: string }) {
  const { t } = useTranslation();
  return (
    <nav className="grid grid-cols-3 items-center gap-x-2 gap-y-1 text-sm text-kumo-link sm:flex sm:flex-wrap sm:gap-x-4" aria-label={t("quickActions")}>
      {[
        ["active_connection", "peer_id", "activeConnections"],
        ["audit_conn", "peer_id", "deviceIncoming"],
        ["audit_conn", "from_peer", "deviceOutgoing"],
        ["audit_file", "peer_id", "auditFile"],
        ["audit_alarm", "device", "auditAlarm"],
      ].map(([path, field, label]) => (
        <Link key={label} className="inline-flex min-h-9 min-w-0 items-center [overflow-wrap:anywhere] hover:underline max-sm:min-h-11"
          to={`/${path}?${field}=${encodeURIComponent(peerId)}&exact_${field}=true`}>
          {t(label)}
        </Link>
      ))}
    </nav>
  );
}

function LazyDetails({ title, children }: { title: string; children: ReactNode }) {
  const [expanded, setExpanded] = useState(false);
  return (
    <details onToggle={(event) => setExpanded(event.currentTarget.open)}>
      <summary className="min-h-11 cursor-pointer rounded-xl p-3 text-sm font-medium text-kumo-link focus-visible:outline-2 focus-visible:outline-kumo-brand">
        {title}
      </summary>
      {expanded && <div className="min-w-0 px-3 pb-3">{children}</div>}
    </details>
  );
}

function EffectiveStrategy({ rowId, timeZone }: { rowId: number; timeZone?: string }) {
  const { t } = useTranslation();
  const effectiveStrategy = useQuery({
    queryKey: ["peer-effective-strategy", getAuthSessionId(), rowId],
    staleTime: 30_000,
    queryFn: ({ signal }) => apiGet<{ name: string; source: string; revision: number; delivery?: StrategyDeliveryStatus | null } | null>(
      `/api/admin/peer/effective-strategy/${rowId}`, undefined, signal,
    ),
  });

  return (
    <section className="grid gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Button variant="secondary" size="sm" loading={effectiveStrategy.isFetching}
          disabled={effectiveStrategy.isFetching || rowId <= 0} onClick={() => void effectiveStrategy.refetch()}>
          {t("strategyRefresh")}
        </Button>
      </div>
      {effectiveStrategy.data && !effectiveStrategy.isError ? (
        <>
          <dl className="grid gap-3 sm:grid-cols-3">
            <DetailItem label={t("name")} value={effectiveStrategy.data.name} />
            <DetailItem label={t("targetType")} value={t({
              peer: "targetPeer", user: "targetUser",
              device_group: "targetDeviceGroup", default: "strategyDefault",
            }[effectiveStrategy.data.source] ?? "noData")} />
            <DetailItem label={t("version")} value={effectiveStrategy.data.revision} mono />
          </dl>
          <StrategyDelivery delivery={effectiveStrategy.data.delivery} timeZone={timeZone} />
        </>
      ) : (
        <p role={effectiveStrategy.isError ? "alert" : "status"} className="text-sm text-kumo-subtle">
          {t(effectiveStrategy.isPending ? "loading" : effectiveStrategy.error ? "operationFailed" : "strategyNoActive")}
        </p>
      )}
    </section>
  );
}

function ActiveConnections({ peerId, uuid, timeZone }: { peerId: string; uuid: string; timeZone?: string }) {
  const { t } = useTranslation();
  const activeConnections = useQuery({
    queryKey: ["peer-info-active-connections", getAuthSessionId(), peerId, uuid],
    gcTime: 0,
    refetchInterval: 15_000,
    refetchOnWindowFocus: true,
    queryFn: ({ signal }) =>
      apiGet<ListResult<ActiveConnection>>("/api/admin/active_connection/list", {
        page: 1,
        page_size: ACTIVE_CONNECTION_PAGE_SIZE,
        peer_id: peerId,
        exact_peer_id: true,
        uuid,
      }, signal),
  });

  return (
    <section className="grid min-w-0 gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span role="status" className="text-xs text-kumo-subtle">
          {activeConnections.isSuccess
            ? t("activeConnectionCount", { count: activeConnections.data.total })
            : "—"}
        </span>
      </div>
      <div className="overflow-x-auto rounded-lg border border-kumo-line">
        <Table>
          <Table.Header>
            <Table.Row>
              <Table.Head>{t("connId")}</Table.Head>
              <Table.Head>{t("uuid")}</Table.Head>
              <Table.Head>{t("updatedAt")}</Table.Head>
            </Table.Row>
          </Table.Header>
          <Table.Body>
            {activeConnections.isSuccess && activeConnections.data.list.map((conn) => (
              <Table.Row key={conn.id}>
                <Table.Cell>
                  <span className="font-mono text-xs tabular-nums">
                    {conn.conn_id}
                  </span>
                </Table.Cell>
                <Table.Cell>
                  <span className="block max-w-40 truncate font-mono text-xs">
                    {conn.uuid || "—"}
                  </span>
                </Table.Cell>
                <Table.Cell>
                  {formatDateTime(conn.updated_at, timeZone)}
                </Table.Cell>
              </Table.Row>
            ))}
          </Table.Body>
        </Table>
        {activeConnections.isLoading && (
          <TableState tone="loading">{t("loading")}</TableState>
        )}
        {activeConnections.error && (
          <TableState tone="error">
            {t("operationFailed")}
            <Button size="sm" variant="secondary" disabled={activeConnections.isFetching}
              onClick={() => void activeConnections.refetch()}>{t("retryLoad")}</Button>
          </TableState>
        )}
        {!activeConnections.isLoading &&
          !activeConnections.error &&
          (activeConnections.data?.list ?? []).length === 0 && (
            <TableState tone="empty">{t("noData")}</TableState>
          )}
      </div>
    </section>
  );
}
