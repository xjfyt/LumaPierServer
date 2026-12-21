import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { X } from "@phosphor-icons/react";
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
import { deviceGroupName } from "./DeviceSummary";
import { TableState } from "./TableState";
import { DeviceWakeAction } from "./DeviceWakeControl";
import { PeerQuickActions } from "./PeerQuickActions";
import { ConnectionPreview } from "../features/roles/ConnectionPreview";
import { fleetLabels } from "../resource/fleetLabels";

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
  return (
    <div className="min-w-0 rounded-md border border-kumo-line bg-kumo-base px-3 py-2">
      <dt className="text-xs font-medium text-kumo-subtle">{label}</dt>
      <dd
        className={`mt-1 break-words text-sm text-kumo-default ${
          mono ? "font-mono text-xs tabular-nums" : ""
        }`}
      >
        {textValue(value)}
      </dd>
    </div>
  );
}

function StatusPill({ presence }: { presence: DevicePresence }) {
  const { t } = useTranslation();
  const online = presence === "online";
  return (
    <span
      className={`inline-flex min-h-7 items-center gap-2 rounded-md border px-2.5 text-xs font-medium ${
        online
          ? "border-kumo-success/25 bg-kumo-success-tint/60 text-kumo-success"
          : "border-kumo-line bg-kumo-base text-kumo-subtle"
      }`}
    >
      <span
        className={`inline-flex size-2.5 rounded-full ${
          online ? "bg-kumo-success" : "bg-kumo-subtle/60"
        }`}
        aria-hidden="true"
      />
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
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState(false);
  const [wakeOpen, setWakeOpen] = useState(false);
  const isAdmin = useOutletContext<boolean>() === true;
  const panel = useRef<HTMLElement>(null);
  const adminConfig = usePublicAdminConfig();
  const displayTimeZone = adminConfig.data?.timezone?.trim() || undefined;
  const peerId = String(row.id ?? "");
  const rowId = numberValue(row.row_id);
  const uuid = String(row.uuid ?? "");
  const presence = devicePresence(row.last_online_time, row.as_of);
  const authSessionId = getAuthSessionId();

  const activeConnections = useQuery({
    queryKey: ["peer-info-active-connections", authSessionId, peerId, uuid],
    subscribed: open,
    gcTime: 0,
    enabled: open && scope === "admin" && Boolean(peerId || uuid),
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

  const effectiveStrategy = useQuery({
    queryKey: ["peer-effective-strategy", authSessionId, row.row_id],
    enabled: open && scope === "admin" && Boolean(row.row_id),
    queryFn: () => apiGet<{ name: string; source: string; revision: number; delivery?: StrategyDeliveryStatus | null } | null>(
      `/api/admin/peer/effective-strategy/${encodeURIComponent(String(row.row_id))}`,
    ),
  });

  useEffect(() => {
    if (!open || wakeOpen) return;
    const previous = document.activeElement;
    panel.current?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      if (event.key === "Escape") setOpen(false);
      if (event.key !== "Tab" || !panel.current) return;
      const items = [...panel.current.querySelectorAll<HTMLElement>(
        "button:enabled, a[href], input:enabled, select:enabled, textarea:enabled, [tabindex='0']",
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
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      if (previous instanceof HTMLElement) previous.focus();
    };
  }, [open, wakeOpen]);

  const heartbeatTime = useMemo(
    () => formatUnixSeconds(row.last_online_time, displayTimeZone),
    [displayTimeZone, row.last_online_time],
  );
  const recordTime = useMemo(
    () => formatDateTime(row.updated_at, displayTimeZone),
    [displayTimeZone, row.updated_at],
  );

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
      </Tooltip>

      {open && (
        <div className="fixed inset-0 z-50">
          <button
            type="button"
            tabIndex={-1}
            aria-label={t("close")}
            className="absolute inset-0 bg-black/35"
            onClick={() => setOpen(false)}
          />
          <aside
            ref={panel}
            tabIndex={-1}
            role="dialog"
            aria-modal="true"
            aria-labelledby="peer-info-title"
            className="absolute inset-y-0 right-0 flex w-full max-w-xl flex-col border-l border-kumo-line bg-kumo-elevated text-kumo-default shadow-xl"
          >
            <div className="flex shrink-0 items-start justify-between gap-3 border-b border-kumo-line px-4 py-4 sm:px-5">
              <div className="min-w-0">
                <h2 id="peer-info-title" className="text-lg font-semibold">
                  {t("deviceSnapshot")}
                </h2>
                <p className="mt-1 break-all text-sm leading-6 text-kumo-subtle">
                  {peerId || textValue(row.hostname)}
                </p>
              </div>
              <Button
                type="button"
                size="sm"
                variant="ghost"
                aria-label={t("close")}
                onClick={() => setOpen(false)}
              >
                <X size={16} />
              </Button>
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto px-4 py-5 [scrollbar-gutter:stable] sm:px-5">
              <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
                <div className="flex flex-wrap items-center gap-2">
                  <StatusPill presence={presence} />
                  <span className="rounded-md border border-kumo-warning/25 bg-kumo-warning-tint/30 px-2.5 py-1 text-xs font-medium text-kumo-warning">
                    {t("deviceSnapshotNotLiveMetrics")}
                  </span>
                </div>
                {isAdmin && rowId > 0 && (
                  <DeviceWakeAction
                    peerId={peerId}
                    rowId={rowId}
                    lastHeartbeat={numberValue(row.last_online_time)}
                    isAdmin={isAdmin}
                    open={wakeOpen}
                    onOpenChange={setWakeOpen}
                  />
                )}
              </div>

              {scope && (scope === "my" || isAdmin) && (
                <div className="mb-4">
                  <PeerQuickActions key={peerId} row={row} scope={scope} details />
                </div>
              )}

              {scope === "admin" && isAdmin && peerId && (
                <div className="mb-4 space-y-3">
                  <nav className="flex flex-wrap gap-x-4 gap-y-2 text-sm text-kumo-link" aria-label={t("quickActions")}>
                    {[
                      ["active_connection", "peer_id", "activeConnections"],
                      ["audit_conn", "peer_id", "auditConn"],
                      ["audit_conn", "from_peer", "fromPeer"],
                      ["audit_file", "peer_id", "auditFile"],
                      ["audit_alarm", "device", "auditAlarm"],
                    ].map(([path, field, label]) => (
                      <Link key={label} className="hover:underline"
                        to={`/${path}?${field}=${encodeURIComponent(peerId)}&exact_${field}=true`}>
                        {t(label)}
                      </Link>
                    ))}
                  </nav>
                  <details className="rounded-lg border border-kumo-line p-3">
                    <summary className="cursor-pointer text-sm font-medium text-kumo-link">{t("connectionGrantPreview")}</summary>
                    <div className="mt-2"><ConnectionPreview deviceId={peerId} /></div>
                  </details>
                </div>
              )}

              <section className="grid gap-3">
                <h3 className="text-sm font-semibold">{t("deviceDataTime")}</h3>
                <dl className="grid gap-3 sm:grid-cols-2">
                  <DetailItem
                    label={t("lastHeartbeatAt")}
                    value={timestampValue(heartbeatTime)}
                  />
                  <DetailItem
                    label={t("deviceRecordUpdatedAt")}
                    value={timestampValue(recordTime)}
                  />
                  <DetailItem
                    label={t("createdAt")}
                    value={timestampValue(formatDateTime(row.created_at, displayTimeZone))}
                  />
                </dl>
              </section>

              {scope === "admin" && rowId > 0 && (
                <DeviceActivity rowId={rowId} peerId={peerId} timeZone={displayTimeZone} />
              )}

              <section className="mt-5 grid gap-3">
                <h3 className="text-sm font-semibold">{t("deviceIdentity")}</h3>
                <dl className="grid gap-3 sm:grid-cols-2">
                  <DetailItem label={t("deviceId")} value={peerId} mono />
                  <DetailItem label={t("uuid")} value={uuid} mono />
                  <DetailItem label={t("hostname")} value={row.hostname} />
                  <DetailItem label={t("alias")} value={row.alias} />
                  <DetailItem label={isAdmin && scope === "admin" ? fleetLabels(i18n.language).localUser : t("username")} value={row.username} />
                  {isAdmin && scope === "admin" && typeof row.owner_name === "string" && (
                    <DetailItem label={fleetLabels(i18n.language).owner}
                      value={row.owner_id === 0 ? fleetLabels(i18n.language).unassigned : row.owner_name || "#" + row.owner_id} />
                  )}
                  <DetailItem label={t("ip")} value={row.last_online_ip} mono />
                </dl>
              </section>

              <section className="mt-5 grid gap-3">
                <h3 className="text-sm font-semibold">{t("hardwareSystem")}</h3>
                <dl className="grid gap-3 sm:grid-cols-2">
                  <DetailItem label={t("cpu")} value={row.cpu} />
                  <DetailItem label={t("memory")} value={row.memory} />
                  <DetailItem label={t("os")} value={row.os} />
                  <DetailItem label={t("version")} value={row.version} />
                  <DetailItem label={t("targetDeviceGroup")} value={deviceGroupName(row, t)} />
                  <DetailItem label={t("userId")} value={row.user_id} mono />
                </dl>
                <p className="rounded-md border border-kumo-line bg-kumo-base px-3 py-2 text-xs leading-5 text-kumo-subtle">
                  {t("standardClientMetricsHint")}
                </p>
              </section>

              {scope === "admin" && (
                <section className="mt-5 grid gap-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <h3 className="text-sm font-semibold">{t("effectiveStrategy")}</h3>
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
                      <StrategyDelivery delivery={effectiveStrategy.data.delivery} timeZone={displayTimeZone} />
                    </>
                  ) : (
                    <p role={effectiveStrategy.isError ? "alert" : "status"} className="text-sm text-kumo-subtle">
                      {t(effectiveStrategy.isPending ? "loading" : effectiveStrategy.error ? "operationFailed" : "strategyNoActive")}
                    </p>
                  )}
                </section>
              )}

              {scope === "admin" && (
                <section className="mt-5 grid gap-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <h3 className="text-sm font-semibold">{t("activeConnections")}</h3>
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
                              {formatDateTime(conn.updated_at, displayTimeZone)}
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
                        {(activeConnections.error as Error).message ||
                          t("operationFailed")}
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
              )}
            </div>
          </aside>
        </div>
      )}
    </>
  );
}
