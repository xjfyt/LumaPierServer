import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";
import { ArrowClockwise, MagnifyingGlass } from "@phosphor-icons/react";
import { Button } from "@cloudflare/kumo/components/button";
import { formatUnixSeconds } from "../lib/dateFormat";
import type { ColumnDef } from "../resource/types";

type Group = Record<string, unknown>;

export function DeviceGroupToolbar({ value, change, refresh, pending, asOf, zone }: {
  value: string;
  change: (value: string) => void;
  refresh: () => void;
  pending: boolean;
  asOf?: number;
  zone?: string;
}) {
  const { t } = useTranslation();
  return (
    <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
      <label className="flex w-full items-center gap-2 rounded-lg border border-kumo-line bg-kumo-base px-3 text-sm shadow-sm focus-within:outline-2 focus-within:outline-kumo-focus sm:w-72">
        <MagnifyingGlass className="shrink-0 text-kumo-subtle" size={17} aria-hidden />
        <input className="min-h-11 min-w-0 flex-1 placeholder:text-kumo-placeholder focus:outline-none sm:min-h-9"
          type="search" aria-label={t("groupNameSearch")} placeholder={t("groupNameSearch")} maxLength={255}
          value={value} onChange={(event) => change(event.target.value)} />
      </label>
      <div className="flex flex-wrap items-center gap-2">
        {asOf != null && <span className="text-xs tabular-nums text-kumo-subtle">
          {t("updatedAt")} {formatUnixSeconds(asOf, zone)}
        </span>}
        <Button variant="secondary" disabled={pending} onClick={refresh} aria-label={t("refresh")} title={t("refresh")}>
          <ArrowClockwise size={16} aria-hidden />
        </Button>
      </div>
    </div>
  );
}

interface Counts {
  devices: number;
  online_devices: number;
  offline_devices: number;
  no_heartbeat_devices: number;
  stale_devices: number;
  disabled_devices: number;
}

function counts(row: Group): Counts | undefined {
  if (!Number.isInteger(row.id) || !row.presence || typeof row.presence !== "object") return;
  const value = row.presence as Counts;
  const { devices, online_devices, offline_devices, no_heartbeat_devices, stale_devices, disabled_devices } = value;
  if ([devices, online_devices, offline_devices, no_heartbeat_devices, stale_devices, disabled_devices]
    .every((n) => Number.isSafeInteger(n) && n >= 0 && n <= devices)
    && online_devices + offline_devices + no_heartbeat_devices === devices && stale_devices <= offline_devices) return value;
}

function GroupRate({ row }: { row: Group }) {
  const { t, i18n } = useTranslation();
  const data = counts(row);
  if (!data) return "—";
  const fraction = data.devices ? data.online_devices / data.devices : null;
  const devices = `/peers?group_id=${row.id}`;
  return (
    <div className="grid min-w-28 max-w-52 gap-1.5 text-sm tabular-nums">
      <div className="flex flex-wrap items-baseline justify-between gap-x-3">
        <span>
          <Link to={devices + "&online=true"} className="text-kumo-link hover:underline"
            aria-label={`${row.name} · ${t("online")} ${data.online_devices}`}>{data.online_devices.toLocaleString(i18n.language)}</Link>
          <span className="mx-1 text-kumo-subtle">/</span>
          <Link to={devices} className="hover:underline" aria-label={`${row.name} · ${t("allDevices")} ${data.devices}`}>
            {data.devices.toLocaleString(i18n.language)}
          </Link>
        </span>
        <span className="text-xs text-kumo-subtle">
          {fraction == null ? "—" : fraction.toLocaleString(i18n.language, { style: "percent", maximumFractionDigits: 1 })}
        </span>
      </div>
      <div className="h-1.5 rounded-full bg-kumo-tint" aria-hidden>
        <div className="h-full rounded-full bg-teal-500" style={{ width: (fraction ?? 0) * 100 + "%" }} />
      </div>
    </div>
  );
}

function GroupChecks({ row }: { row: Group }) {
  const { t, i18n } = useTranslation();
  const data = counts(row);
  if (!data) return "—";
  const items = [
    ["offline", "offline", data.offline_devices],
    ["unreported", "noHeartbeat", data.no_heartbeat_devices],
    ["stale", "fleetInspectionStale", data.stale_devices],
    ["disabled", "fleetInspectionDisabled", data.disabled_devices],
  ] as const;
  return (
    <div className="flex max-w-72 flex-wrap gap-1.5">
      {items.some(([, , n]) => n > 0)
        ? items.map(([filter, key, value]) => value > 0 && (
          <Link key={filter} to={`/peers?group_id=${row.id}&inspection=${filter}`}
            aria-label={`${row.name} · ${t(key)} ${value}`}
            className="rounded-md bg-kumo-tint px-2 py-1 text-xs hover:text-kumo-link hover:underline">
            {t(key)} <strong className="font-semibold tabular-nums">{value.toLocaleString(i18n.language)}</strong>
          </Link>
        ))
        : <span className="text-sm text-kumo-subtle">{t(data.devices ? "groupAllOnline" : "groupNoDevices")}</span>}
    </div>
  );
}

export const groupPresenceColumns: ColumnDef[] = [
  { key: "__group_rate", label: "groupOnlineRate", render: (row) => <GroupRate row={row} /> },
  { key: "__group_checks", label: "fleetInspection", render: (row) => <GroupChecks row={row} /> },
];
