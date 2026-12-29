import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { useState, type ThHTMLAttributes } from "react";
import { Button } from "@cloudflare/kumo/components/button";
import { Dialog } from "@cloudflare/kumo/components/dialog";
import { Table } from "@cloudflare/kumo/components/table";
import {
  ArrowClockwise, ArrowRight, ArrowUpRight, Clock, ClockClockwise, Desktop,
  FolderOpen, MonitorPlay, PlugsConnected, Plus, ShareNetwork, SignIn, Users, X,
} from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import { useViewEntrance } from "../lib/useViewEntrance";
import { ActivityTrend, type DailyActivity } from "../components/ActivityTrend";
import { ClientBundleDownloads } from "../components/ClientBundleDownloads";
import { ConnectionAuditDuration } from "../components/ConnectionAuditDetails";
import { DesktopOverview, type DesktopSnapshot } from "../components/DesktopOverview";
import { DeviceSystemIcon } from "../components/DeviceSummary";
import { resourceFormDialogPanelClass } from "../components/DialogLayout";
import { FleetChecks, FleetPresence, type FleetTotals } from "../components/FleetOverview";
import { InlineMessage } from "../components/InlineMessage";
import { InviteUser } from "../components/InviteUser";
import { TableScrollRegion } from "../components/TableScrollRegion";
import { TableState } from "../components/TableState";
import { WelcomeConfiguration, type ClientConfiguration } from "../components/WelcomeConfiguration";
import { validActivityDays } from "../lib/activitySeries";
import { usePublicAdminConfig } from "../lib/adminTitle";
import { apiGet } from "../lib/api";
import { getAuthSessionId } from "../lib/auth";
import { formatDateTime } from "../lib/dateFormat";
import { overviewStart } from "../lib/overviewStart";
import { AccountBreakdown, AttentionQueue, ManagementShortcuts, type ManagementTotals } from "./ManagementHub";
import "./OverviewPage.css";

interface Overview {
  activity?: DailyActivity[];
  desktop_live?: DesktopSnapshot | null;
  generated_at: string;
  version: string;
  start_time: string;
  uptime_seconds: number;
  totals: FleetTotals & ManagementTotals & {
    active_connections: number;
    share_records: number;
    login_logs: number;
    audit_connections: number;
    audit_files: number;
  };
  platforms: { name: string; count: number }[];
  recent_logins: {
    id: number;
    user_id: number;
    display_name?: string;
    client: string;
    ip: string;
    type: string;
    platform: string;
    created_at?: string | null;
  }[];
  recent_connections: {
    id: number;
    action: string;
    conn_id: number;
    peer_id: string;
    from_peer: string;
    peer_name?: string;
    from_name?: string;
    duration_seconds?: number | null;
    end_status?: "closed" | "active" | "unknown";
    ip: string;
    created_at?: string | null;
  }[];
}

const columnHeaderProps: ThHTMLAttributes<HTMLTableCellElement> = { scope: "col" };

export function OverviewPage() {
  const { t } = useTranslation();
  const cache = useQueryClient();
  const session = getAuthSessionId();
  const adminConfig = usePublicAdminConfig();
  const displayTimeZone = adminConfig.data?.timezone?.trim() || undefined;
  const auditTimeZone = adminConfig.data?.audit_timezone;
  const [live, setLive] = useState(false);
  const [range, setRange] = useState<7 | 30>(7);
  const [open, setOpen] = useState(false);
  const overview = useQuery({
    queryKey: ["overview", session, range],
    queryFn: ({ signal }) => apiGet<Overview>("/api/admin/overview", range === 7 ? undefined : { days: range }, signal),
    refetchInterval: live ? 30_000 : false,
    placeholderData: keepPreviousData,
  });

  const data = overview.data ?? cache.getQueryData<Overview>(["overview", session, range === 7 ? 30 : 7]);
  const firstDevice = data?.totals.devices === 0 && !data.desktop_live?.online_devices;
  const deployment = useQuery({
    queryKey: ["welcome-configuration", session],
    queryFn: ({ signal }) => apiGet<ClientConfiguration>("/api/admin/config/deployment", undefined, signal),
    enabled: open,
    gcTime: 0,
  });
  const refresh = () => {
    void overview.refetch();
    if (open) {
      void deployment.refetch();
      void cache.invalidateQueries({ queryKey: ["client-bundle", session] });
    }
  };
  if (!data && overview.isLoading) {
    return <TableState tone="loading">{t("loading")}</TableState>;
  }
  if (!data) {
    return (
      <TableState tone="error">
        {overview.error?.message || t("operationFailed")}
        <Button variant="secondary" onClick={refresh}>{t("retryLoad")}</Button>
      </TableState>
    );
  }

  const clientSetup = (
    <WelcomeConfiguration config={deployment.data} error={deployment.error}>
      {deployment.isError && <Button variant="secondary" onClick={() => void deployment.refetch()}>{t("retryLoad")}</Button>}
      <ClientBundleDownloads />
    </WelcomeConfiguration>
  );
  const activity = validActivityDays(data.activity) ? data.activity : undefined;
  const mismatch = activity?.length !== range;
  return (
    <div className="ops-overview">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="font-semibold">{t("overview")}</h1>
          <p className="mt-1 flex items-center gap-1.5 text-xs tabular-nums text-kumo-subtle">
            <Clock size={14} className="shrink-0" aria-hidden />
            {t("updatedAt")} {formatDateTime(data.generated_at, displayTimeZone)}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2 sm:gap-3">
          <button type="button" role="switch" aria-checked={live} title={t("autoRefresh30s")}
            aria-label={t("autoRefresh30s")} onClick={() => setLive(!live)} className="ops-switch">
            <span aria-hidden />{t("opsAuto")} · 30s
          </button>
          <Button variant="secondary" disabled={overview.isFetching || deployment.isFetching}
            onClick={refresh} title={t("refresh")} aria-label={t("refresh")}>
            <ArrowClockwise size={17} aria-hidden className={overview.isFetching ? "motion-safe:animate-spin" : ""} />
          </Button>
          <InviteUser />
          <Dialog.Root open={open} onOpenChange={setOpen}>
            <Dialog.Trigger render={<Button variant="primary" />}>
              <Plus size={17} weight="bold" aria-hidden />{t("clientConnection")}
            </Dialog.Trigger>
            <Dialog className={`${resourceFormDialogPanelClass} ops-setup`}>
              <Dialog.Title className="sr-only">{t("clientConnection")}</Dialog.Title>
              <div className="min-h-0 overflow-auto overscroll-contain">{clientSetup}</div>
              <div className="flex shrink-0 justify-end gap-2 border-t border-kumo-line p-3">
                <Button variant="secondary" onClick={refresh} disabled={deployment.isFetching || overview.isFetching}>
                  <ArrowClockwise size={16} aria-hidden />{t("refresh")}
                </Button>
                <Dialog.Close render={<Button variant="primary" />}><X size={15} aria-hidden />{t("close")}</Dialog.Close>
              </div>
            </Dialog>
          </Dialog.Root>
        </div>
      </header>
      {overview.error && (
        <InlineMessage tone="error">{t(mismatch ? "opsRangeFailed" : "overviewStale")} {overview.error.message}</InlineMessage>
      )}
      {firstDevice && (
        <section className="admin-surface flex flex-wrap items-center justify-between gap-3 border border-kumo-line px-5 py-3">
          <p className="max-w-3xl text-sm leading-6 text-kumo-subtle">{t("firstDeviceHint")}</p>
          <Link to="/diagnostics" className="ops-link">{t("diagnostics")}<ArrowRight size={14} aria-hidden /></Link>
        </section>
      )}
      <OverviewMetrics data={data} auditTimeZone={auditTimeZone} />
      <DesktopOverview snapshot={data.desktop_live} />
      <ManagementShortcuts />
      <div className="ops-columns">
        <div className="ops-stack ops-feed">
          <RecentActivity data={data} timeZone={auditTimeZone ?? "UTC"} />
          <ResourceTotals totals={data.totals} />
        </div>
        <div className="ops-stack content-start">
          <AttentionQueue totals={data.totals} auditDay={activity?.at(-1)?.day} />
          <AccountBreakdown totals={data.totals} />
        </div>
      </div>
      <div className="ops-columns">
        <ActivityTrend days={data.activity} auditTimeZone={auditTimeZone}
          pending={overview.isPlaceholderData} range={range} changeRange={(next) => {
            if (next === range && mismatch) void overview.refetch();
            else setRange(next);
          }} />
        <FleetPresence totals={data.totals} />
      </div>
      <div className="ops-columns items-start">
        <Platforms data={data} />
        <FleetChecks totals={data.totals} />
      </div>
      <footer className="flex flex-wrap justify-between gap-2 text-xs tabular-nums text-kumo-subtle">
        <Link to="/diagnostics" className="ops-link">{t("consoleVersion")} {data.version}<ArrowUpRight size={14} aria-hidden /></Link>
        <span>{t("uptime")} {formatDuration(data.uptime_seconds)} · {t("startedAt", { value: overviewStart(data, displayTimeZone) })}</span>
      </footer>
    </div>
  );
}

function OverviewMetrics({ data, auditTimeZone }: { data: Overview; auditTimeZone?: string }) {
  const { t, i18n } = useTranslation();
  const { totals } = data;
  const activity = validActivityDays(data.activity) ? data.activity : undefined;
  const today = activity?.at(-1);
  const yesterday = activity?.at(-2);
  const items = [
    ["opsDeviceCount", totals.devices, "/peers", Desktop, "blue",
      t("opsOnlineDevices", { count: totals.online_devices })],
    ["opsUsers", totals.users, "/users", Users, "amber", t("adminCount", { count: totals.admins })],
    ["activeConnections", totals.active_connections, "/active_connection", PlugsConnected, "teal",
      `${t("auditConn")} · ${totals.audit_connections.toLocaleString(i18n.language)}`],
    ["opsSessions", today?.sessions, today && auditTimeZone ? `/audit_conn?from=${today.day}&to=${today.day}` : "/audit_conn",
      MonitorPlay, "violet", yesterday ? t("opsYesterday", { value: yesterday.sessions.toLocaleString(i18n.language) }) : "—"],
  ] as const;
  return (
    <div className="ops-metrics">
      {items.map(([label, value, to, Icon, color, hint]) => (
        <Link key={label} className="admin-surface ops-metric" to={to}>
          <div className="flex items-center gap-2">
            <span className="ops-icon" data-color={color}><Icon size={20} weight="duotone" aria-hidden /></span>
            <h2 className="flex-1 text-sm font-medium text-kumo-subtle">{t(label)}</h2>
            <ArrowUpRight className="ops-arrow shrink-0" size={16} aria-hidden />
          </div>
          <div className="mt-2 flex flex-wrap items-baseline justify-between gap-x-2 gap-y-1">
            <strong>{value?.toLocaleString(i18n.language) ?? "—"}</strong>
            <span className="text-xs text-kumo-subtle">{hint}</span>
          </div>
        </Link>
      ))}
    </div>
  );
}

function ResourceTotals({ totals }: { totals: Overview["totals"] }) {
  const { t, i18n } = useTranslation();
  const items = [
    ["auditConn", totals.audit_connections, "/audit_conn", ClockClockwise],
    ["shareRecords", totals.share_records, "/share_record", ShareNetwork],
    ["loginLogs", totals.login_logs, "/login_log", SignIn],
    ["auditFile", totals.audit_files, "/audit_file", FolderOpen],
  ] as const;
  return (
    <section className="admin-surface grid grid-cols-2 gap-2 border border-kumo-line p-3 sm:grid-cols-4" aria-label={t("opsSystemTotals")}>
      {items.map(([label, value, to, Icon]) => (
        <Link key={label} to={to} className="rounded-lg p-2 hover:bg-kumo-tint">
          <h2 className="flex items-center gap-1.5 text-xs text-kumo-subtle"><Icon size={17} className="shrink-0" aria-hidden />{t(label)}</h2>
          <strong className="mt-1 block break-words text-lg font-semibold tabular-nums">{value.toLocaleString(i18n.language)}</strong>
        </Link>
      ))}
    </section>
  );
}

function Platforms({ data }: { data: Overview }) {
  const { t, i18n } = useTranslation();
  return (
    <section className="admin-surface min-w-0 border border-kumo-line p-4 sm:p-5">
      <h2 className="mb-4 font-semibold" title={t("platformBreakdownHint")}>{t("platformBreakdown")}</h2>
      {!data.platforms.length && <TableState tone="empty">{t("noData")}</TableState>}
      <ul className="space-y-3">
        {data.platforms.map(({ name, count }) => (
          <li key={name} className="grid grid-cols-[minmax(0,6.5rem)_1fr_auto] items-center gap-3 text-sm">
            <div className="flex items-center gap-2">
              <DeviceSystemIcon os={name} />
              <span className="break-words">{name === "Unknown" ? t("opsUnknown") : name === "Other" ? t("opsOther") : name}</span>
            </div>
            <span className="h-1.5 overflow-hidden rounded-full bg-kumo-tint">
              <span className="block h-full rounded-full bg-kumo-brand" style={{ width: count * 100 / Math.max(data.totals.devices, 1) + "%" }} />
            </span>
            <span className="font-medium tabular-nums">{count.toLocaleString(i18n.language)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

function RecentActivity({ data, timeZone }: { data: Overview; timeZone: string }) {
  const { t } = useTranslation();
  const [login, setLogin] = useState(false);
  const recent = useViewEntrance(login);
  return (
    <section className="admin-surface min-w-0 border border-kumo-line p-4 sm:p-5">
      <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
        <div role="group" className="ops-feed-switch" aria-label={t("opsLatest")}>
          <button type="button" aria-pressed={!login} onClick={() => setLogin(false)}>{t("opsRecentConnections")}</button>
          <button type="button" aria-pressed={login} onClick={() => setLogin(true)}>{t("opsRecentLogins")}</button>
        </div>
        <Link className="ops-link" to={login ? "/login_log" : "/audit_conn"}>{t("opsAll")}<ArrowRight size={14} aria-hidden /></Link>
      </div>
      <div ref={recent} className="min-w-0">
        {login ? <RecentLoginTable rows={data.recent_logins} timeZone={timeZone} />
          : <RecentConnectionTable rows={data.recent_connections} timeZone={timeZone} />}
      </div>
    </section>
  );
}

function RecentLoginTable({ rows, timeZone }: { rows: Overview["recent_logins"]; timeZone: string }) {
  const { t } = useTranslation();
  if (!rows.length) return <TableState tone="empty">{t("noData")}</TableState>;
  return (
    <TableScrollRegion label={t("loginLogs")} className="ops-recent [&_th]:whitespace-nowrap [&_td]:whitespace-nowrap">
      <Table>
        <caption className="sr-only">{t("loginLogs")}</caption>
        <Table.Header>
          <Table.Row>
            <Table.Head {...columnHeaderProps}>{t("userId")}</Table.Head>
            <Table.Head {...columnHeaderProps}>{t("ip")}</Table.Head>
            <Table.Head {...columnHeaderProps}>{t("client")}</Table.Head>
            <Table.Head {...columnHeaderProps}>{t("createdAt")}</Table.Head>
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {rows.map((row) => (
            <Table.Row key={row.id}>
              <Table.Cell data-label={t("userId")}>
                <Link className="ops-identity" to={`/login_log?user_id=${row.user_id}`}>
                  {row.display_name && <span title={row.display_name}>{row.display_name}</span>}
                  <span>{row.user_id}</span>
                </Link>
              </Table.Cell>
              <Table.Cell data-label={t("ip")}>{row.ip || "—"}</Table.Cell>
              <Table.Cell data-label={t("client")}>{row.client || row.platform || "—"}</Table.Cell>
              <Table.Cell data-label={t("createdAt")}>{formatDateTime(row.created_at, timeZone) || "—"}</Table.Cell>
            </Table.Row>
          ))}
        </Table.Body>
      </Table>
    </TableScrollRegion>
  );
}

function RecentDevice({ id, name, field }: { id: string; name?: string; field: "peer_id" | "from_peer" }) {
  if (!id) return "—";
  const search = new URLSearchParams({ [field]: id, [`exact_${field}`]: "true" });
  return (
    <Link className="ops-identity" to={`/audit_conn?${search}`}>
      {name && <span title={name}>{name}</span>}
      <span title={id}>{id}</span>
    </Link>
  );
}

function RecentConnectionTable({ rows, timeZone }: { rows: Overview["recent_connections"]; timeZone: string }) {
  const { t } = useTranslation();
  if (!rows.length) return <TableState tone="empty">{t("noData")}</TableState>;
  return (
    <TableScrollRegion label={t("auditConn")} className="ops-recent [&_th]:whitespace-nowrap [&_td]:whitespace-nowrap">
      <Table>
        <caption className="sr-only">{t("auditConn")}</caption>
        <Table.Header>
          <Table.Row>
            <Table.Head {...columnHeaderProps}>{t("deviceId")}</Table.Head>
            <Table.Head {...columnHeaderProps}>{t("fromPeer")}</Table.Head>
            <Table.Head {...columnHeaderProps}>{t("auditDuration")}</Table.Head>
            <Table.Head {...columnHeaderProps}>{t("createdAt")}</Table.Head>
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {rows.map((row) => (
            <Table.Row key={row.id}>
              <Table.Cell data-label={t("deviceId")}><RecentDevice field="peer_id" id={row.peer_id} name={row.peer_name} /></Table.Cell>
              <Table.Cell data-label={t("fromPeer")}><RecentDevice field="from_peer" id={row.from_peer} name={row.from_name} /></Table.Cell>
              <Table.Cell data-label={t("auditDuration")}>
                {row.end_status === "active"
                  ? <span className="ops-active">{t("auditReportedActive")}</span>
                  : <ConnectionAuditDuration row={row} />}
              </Table.Cell>
              <Table.Cell data-label={t("createdAt")}>
                <time className="block">{formatDateTime(row.created_at, timeZone) || "—"}</time>
                <span className="text-xs text-kumo-subtle">{t("connId")} {row.conn_id || "—"}</span>
              </Table.Cell>
            </Table.Row>
          ))}
        </Table.Body>
      </Table>
    </TableScrollRegion>
  );
}

function formatDuration(seconds: number) {
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (days > 0) return `${days}d ${hours}h`;
  if (hours > 0) return `${hours}h ${minutes}m`;
  return `${minutes}m`;
}
