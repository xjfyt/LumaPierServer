import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { useState, type ThHTMLAttributes } from "react";
import { Button } from "@cloudflare/kumo/components/button";
import { Checkbox } from "@cloudflare/kumo/components/checkbox";
import { Table } from "@cloudflare/kumo/components/table";
import {
  AddressBook,
  ChartBar,
  ClockCounterClockwise,
  Desktop,
  PlugsConnected,
  ArrowClockwise,
  ArrowUpRight,
  ShareNetwork,
  SquaresFour,
  ShieldCheck,
  SignIn,
  Users,
} from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import { TableState } from "../components/TableState";
import { TableScrollRegion } from "../components/TableScrollRegion";
import { WelcomeConfiguration, type ClientConfiguration } from "../components/WelcomeConfiguration";
import { InviteUser } from "../components/InviteUser";
import { ClientBundleDownloads } from "../components/ClientBundleDownloads";
import { ActivityTrend, type DailyActivity } from "../components/ActivityTrend";
import { InlineMessage } from "../components/InlineMessage";
import { useAppBranding, usePublicAdminConfig } from "../lib/adminTitle";
import { apiGet } from "../lib/api";
import { getAuthSessionId } from "../lib/auth";
import { formatDateTime } from "../lib/dateFormat";
import { overviewStart } from "../lib/overviewStart";

interface Overview {
  activity?: DailyActivity[];
  generated_at: string;
  version: string;
  start_time: string;
  uptime_seconds: number;
  totals: {
    users: number;
    admins: number;
    devices: number;
    online_devices: number;
    active_connections: number;
    address_books: number;
    share_records: number;
    login_logs: number;
    audit_connections: number;
    audit_files: number;
  };
  platforms: { name: string; count: number }[];
  recent_logins: {
    id: number;
    user_id: number;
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
    ip: string;
    created_at?: string | null;
  }[];
}

const columnHeaderProps: ThHTMLAttributes<HTMLTableCellElement> = { scope: "col" };

export function OverviewPage() {
  const { t, i18n } = useTranslation();
  const cache = useQueryClient();
  const { title } = useAppBranding();
  const adminConfig = usePublicAdminConfig();
  const displayTimeZone = adminConfig.data?.timezone?.trim() || undefined;
  const auditTimeZone = adminConfig.data?.audit_timezone ?? "UTC";
  const [live, setLive] = useState(false);
  const overview = useQuery({
    queryKey: ["overview", getAuthSessionId()],
    queryFn: () => apiGet<Overview>("/api/admin/overview"),
    refetchInterval: live ? 30_000 : false,
  });
  const deployment = useQuery({
    queryKey: ["welcome-configuration", getAuthSessionId()],
    queryFn: ({ signal }) => apiGet<ClientConfiguration>("/api/admin/config/deployment", undefined, signal),
    gcTime: 0,
  });

  if (overview.isLoading) {
    return <TableState tone="loading">{t("loading")}</TableState>;
  }
  if (!overview.data) {
    return (
      <TableState tone="error">
        {(overview.error as Error)?.message || t("operationFailed")}
        <Button variant="secondary" onClick={() => void overview.refetch()}>{t("retryLoad")}</Button>
      </TableState>
    );
  }

  const data = overview.data;
  const maxPlatform = Math.max(1, ...data.platforms.map((row) => row.count));
  const onlineRate = data.totals.devices > 0
    ? new Intl.NumberFormat(i18n.language, { style: "percent", maximumFractionDigits: 1 })
      .format(data.totals.online_devices / data.totals.devices)
    : "";
  const clientSetup = (
    <WelcomeConfiguration key="client-setup" config={deployment.data} error={deployment.error}>
      <ClientBundleDownloads />
    </WelcomeConfiguration>
  );

  return (
    <div className="mx-auto max-w-[1600px] space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="max-w-full break-words text-2xl font-semibold">{t("welcomeTitle", { name: title })}</h1>
        <div className="flex flex-wrap items-center gap-2">
          <span className="rounded-md border border-kumo-line bg-kumo-base px-2 py-1 text-xs tabular-nums text-kumo-subtle" title={t("consoleVersion")}>
            <span className="hidden sm:inline">{t("consoleVersion")} </span>{data.version}
          </span>
          <Link to="/peers?view=wall" className="inline-flex min-h-9 items-center gap-1.5 rounded-md px-3 text-sm font-medium text-kumo-link hover:bg-kumo-tint">
            <SquaresFour size={16} aria-hidden />{t("deviceWall")}
          </Link>
          <Button variant="secondary" disabled={overview.isFetching || deployment.isFetching} onClick={() => {
            void overview.refetch();
            void deployment.refetch();
            void cache.invalidateQueries({ queryKey: ["client-bundle", getAuthSessionId()] });
          }}>
            <ArrowClockwise size={16} aria-hidden="true" />
            {t("refresh")}
          </Button>
        </div>
      </div>

      {data.totals.devices === 0 && clientSetup}
      {data.totals.devices === 0 && (
        <section className="admin-surface flex flex-wrap items-center justify-between gap-3 border border-kumo-line px-5 py-4">
          <p className="max-w-3xl text-sm leading-6 text-kumo-subtle">{t("firstDeviceHint")}</p>
          <div className="flex flex-wrap items-center gap-3">
            <Link to="/diagnostics" className="text-sm font-medium text-kumo-link hover:underline">{t("diagnostics")}</Link>
            <InviteUser />
          </div>
        </section>
      )}

      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 className="text-lg font-semibold">{t("serverOverview")}</h2>
        <div className="flex flex-wrap items-center gap-3">
          <span className="text-xs tabular-nums text-kumo-subtle">{t("updatedAt")} {formatDateTime(data.generated_at, displayTimeZone)}</span>
          <Checkbox label={t("autoRefresh30s")} checked={live} onCheckedChange={setLive} />
        </div>
      </div>
      {overview.error && <InlineMessage tone="error">{t("overviewStale")} {overview.error.message}</InlineMessage>}
      <div className="admin-surface grid grid-cols-2 overflow-hidden border border-kumo-line lg:grid-cols-4">
        <MetricCard
          icon={<Users size={22} weight="duotone" />}
          to="/users"
          label={t("users")}
          value={data.totals.users}
          detail={t("adminCount", { count: data.totals.admins })}
        />
        <MetricCard
          icon={<Desktop size={22} weight="duotone" />}
          to="/peers"
          label={t("devices")}
          value={data.totals.devices}
          detail={<Link className="text-kumo-link hover:underline" to="/peers?online=true">
            {data.totals.online_devices} {t("onlineDevices")}{onlineRate && ` · ${onlineRate}`}
          </Link>}
        />
        <MetricCard
          icon={<PlugsConnected size={22} weight="duotone" />}
          to="/active_connection"
          label={t("activeConnections")}
          value={data.totals.active_connections}
          detail={<Link className="text-kumo-link hover:underline" to="/audit_conn">{data.totals.audit_connections} {t("auditConn")}</Link>}
        />
        <MetricCard
          icon={<AddressBook size={22} weight="duotone" />}
          to="/address_book"
          label={t("addressBook")}
          value={data.totals.address_books}
          detail={`${data.totals.share_records} ${t("shareRecords")}`}
        />
      </div>

      {data.totals.devices > 0 && clientSetup}
      <ActivityTrend days={data.activity} auditTimeZone={adminConfig.data?.audit_timezone} />

      <div className="grid gap-5 xl:grid-cols-[minmax(0,0.7fr)_minmax(0,1.3fr)]">
        <section className="admin-surface min-w-0 rounded-xl border border-kumo-line p-4 sm:p-5">
          <div className="mb-4 flex items-center gap-3">
            <ChartBar className="mt-0.5 shrink-0 text-kumo-brand" size={20} />
            <div>
              <h2 className="font-semibold">{t("platformBreakdown")}</h2>
              <p className="mt-1 text-sm text-kumo-subtle">
                {t("platformBreakdownHint")}
              </p>
            </div>
          </div>
          <div className="space-y-3">
            {data.platforms.length === 0 && (
              <TableState tone="empty">{t("noData")}</TableState>
            )}
            {data.platforms.map((row) => (
              <div key={row.name} className="grid gap-1">
                <div className="flex items-center justify-between gap-3 text-sm">
                  <span className="font-medium">{row.name}</span>
                  <span className="font-mono tabular-nums text-kumo-subtle">
                    {row.count}
                  </span>
                </div>
                <div aria-hidden className="h-1.5 overflow-hidden rounded-full bg-kumo-tint">
                  <div
                    className="h-full rounded-full bg-kumo-brand"
                    style={{ width: `${(row.count / maxPlatform) * 100}%` }}
                  />
                </div>
              </div>
            ))}
          </div>
        </section>

        <section className="admin-surface min-w-0 rounded-xl border border-kumo-line p-4 sm:p-5">
          <div className="mb-4 flex items-center gap-3">
            <ClockCounterClockwise
              className="mt-0.5 shrink-0 text-kumo-brand"
              size={20}
            />
            <h2 className="font-semibold">{t("recentActivity")}</h2>
          </div>
          <div className="grid gap-4">
            <RecentLoginTable rows={data.recent_logins} timeZone={auditTimeZone} />
            <RecentConnectionTable rows={data.recent_connections} timeZone={auditTimeZone} />
          </div>
        </section>
      </div>

      <div className="admin-surface grid overflow-hidden rounded-xl border border-kumo-line sm:grid-cols-2 xl:grid-cols-4">
        <MetricCard
          icon={<SignIn size={20} />}
          to="/login_log"
          label={t("loginLogs")}
          value={data.totals.login_logs}
          detail={t("recentLoginEvents")}
          secondary
        />
        <MetricCard
          icon={<ShieldCheck size={20} />}
          to="/audit_file"
          label={t("auditFile")}
          value={data.totals.audit_files}
          detail={t("fileAuditEvents")}
          secondary
        />
        <MetricCard
          icon={<ShareNetwork size={20} />}
          label={t("shareRecords")}
          value={data.totals.share_records}
          detail={t("webClientShares")}
          secondary
        />
        <MetricCard
          icon={<ClockCounterClockwise size={20} />}
          label={t("uptime")}
          value={formatDuration(data.uptime_seconds)}
          detail={t("startedAt", {
            value: overviewStart(data, displayTimeZone),
          })}
          secondary
        />
      </div>
    </div>
  );
}

function MetricCard({
  icon,
  to,
  label,
  value,
  detail,
  secondary = false,
}: {
  icon: React.ReactNode;
  to?: string;
  label: string;
  value: number | string;
  detail: React.ReactNode;
  secondary?: boolean;
}) {
  const { i18n } = useTranslation();
  return (
    <section
      className={secondary
        ? "admin-secondary-metric min-w-0 px-4 py-4 sm:px-5"
        : "admin-primary-metric min-w-0 p-3.5 sm:px-5 sm:py-4"}
    >
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <p className="text-sm font-medium text-kumo-subtle">
            {to ? <Link to={to} className="inline-flex items-center gap-1 hover:text-kumo-link hover:underline [&_svg]:shrink-0">
              {label}<ArrowUpRight size={13} aria-hidden />
            </Link> : label}
          </p>
          <p
            className={`mt-1.5 break-words font-semibold tabular-nums ${
              secondary ? "text-xl" : "text-2xl tracking-tight sm:text-3xl"
            }`}
          >
            {typeof value === "number" ? value.toLocaleString(i18n.language) : value}
          </p>
        </div>
        <div className={`size-7 shrink-0 place-items-center rounded-xl sm:size-10 ${secondary ? "grid text-kumo-subtle" : "admin-metric-icon hidden sm:grid"}`} aria-hidden="true">
          {icon}
        </div>
      </div>
      <p className="mt-1 break-words text-xs leading-5 text-kumo-subtle">
        {detail}
      </p>
    </section>
  );
}

function RecentLoginTable({ rows, timeZone }: { rows: Overview["recent_logins"]; timeZone: string }) {
  const { t } = useTranslation();
  return (
    <TableScrollRegion label={t("loginLogs")} className="rounded-lg border border-kumo-line [&_th]:whitespace-nowrap [&_td]:whitespace-nowrap">
      <Table>
        <caption className="px-3 py-2 text-left text-sm font-medium">
          <Link to="/login_log" className="text-kumo-link hover:underline">{t("loginLogs")}</Link>
        </caption>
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
              <Table.Cell>
                <Link className="text-kumo-link hover:underline" to={`/login_log?user_id=${row.user_id}`}>{row.user_id}</Link>
              </Table.Cell>
              <Table.Cell>{row.ip || "—"}</Table.Cell>
              <Table.Cell>{row.client || row.platform || "—"}</Table.Cell>
              <Table.Cell>{formatDateTime(row.created_at, timeZone) || "—"}</Table.Cell>
            </Table.Row>
          ))}
        </Table.Body>
      </Table>
      {rows.length === 0 && <TableState tone="empty">{t("noData")}</TableState>}
    </TableScrollRegion>
  );
}

function RecentConnectionTable({ rows, timeZone }: { rows: Overview["recent_connections"]; timeZone: string }) {
  const { t } = useTranslation();
  return (
    <TableScrollRegion label={t("auditConn")} className="rounded-lg border border-kumo-line [&_th]:whitespace-nowrap [&_td]:whitespace-nowrap">
      <Table>
        <caption className="px-3 py-2 text-left text-sm font-medium">
          <Link to="/audit_conn" className="text-kumo-link hover:underline">{t("auditConn")}</Link>
        </caption>
        <Table.Header>
          <Table.Row>
            <Table.Head {...columnHeaderProps}>{t("connId")}</Table.Head>
            <Table.Head {...columnHeaderProps}>{t("deviceId")}</Table.Head>
            <Table.Head {...columnHeaderProps}>{t("action")}</Table.Head>
            <Table.Head {...columnHeaderProps}>{t("createdAt")}</Table.Head>
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {rows.map((row) => (
            <Table.Row key={row.id}>
              <Table.Cell>{row.conn_id || "—"}</Table.Cell>
              <Table.Cell>
                {row.peer_id || row.from_peer ? (
                  <Link className="text-kumo-link hover:underline"
                    to={`/audit_conn?${row.peer_id ? "peer_id" : "from_peer"}=${encodeURIComponent(row.peer_id || row.from_peer)}`}>
                    {row.peer_id || row.from_peer}
                  </Link>
                ) : "—"}
              </Table.Cell>
              <Table.Cell>{row.action || "—"}</Table.Cell>
              <Table.Cell>{formatDateTime(row.created_at, timeZone) || "—"}</Table.Cell>
            </Table.Row>
          ))}
        </Table.Body>
      </Table>
      {rows.length === 0 && <TableState tone="empty">{t("noData")}</TableState>}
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
