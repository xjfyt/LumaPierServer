import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Desktop, FolderDashed, Prohibit, UserMinus } from "@phosphor-icons/react";
import { deviceGroupName, deviceSummaryColumns } from "../components/DeviceSummary";
import type { FleetTotals } from "../components/FleetOverview";
import { PeerInfoDrawer } from "../components/PeerInfoDrawer";
import { PeerQuickActions } from "../components/PeerQuickActions";
import { apiGet } from "../lib/api";
import { getAuthSessionId } from "../lib/auth";
import { formatUnixSeconds } from "../lib/dateFormat";
import { devicePresence } from "../lib/devicePresence";
import { validOwnerId } from "../lib/fleetViews";
import { fleetLabels } from "./fleetLabels";
import type { ColumnDef, FilterDef } from "./types";

type Filters = Record<string, string>;
type Totals = FleetTotals & { unassigned_devices?: number };

export function inventoryFilters(fields: FilterDef[]): FilterDef[] {
  const primary = ["id", "hostname", "owner_id", "group_id", "inspection"];
  return [...fields, { name: "owner_id", label: "userId" }]
    .map((field) => ({ ...field, advanced: !primary.includes(field.name) }))
    .sort((a, b) => Number(a.advanced) - Number(b.advanced));
}

export function matchesOwner(id: string, result: { owner_id?: number; list: Record<string, unknown>[] }) {
  return validOwnerId(id) && result.owner_id === Number(id) &&
    result.list.every((row) => row.owner_id === Number(id) && row.user_id === Number(id));
}

export function fleetPreset(filters: Filters, preset: Filters) {
  const next: Filters = { ...preset };
  if (filters.order_by) next.order_by = filters.order_by;
  if (filters.order) next.order = filters.order;
  return next;
}

export function sortInventory(filters: Filters, column: string) {
  const next: Filters = { ...filters, order_by: column };
  if (filters.order_by === column ? filters.order !== "desc" : column === "last_online_time") {
    next.order = "desc";
  } else {
    delete next.order;
  }
  return next;
}

export function FleetManagement({ filters, apply }: { filters: Filters; apply: (next: Filters) => void }) {
  const { t, i18n } = useTranslation();
  const labels = fleetLabels(i18n.language);
  // Keep the same response shape and cache as the dashboard. Counts always
  // describe the whole fleet, never the current page of results.
  const overview = useQuery({
    queryKey: ["overview", getAuthSessionId(), 7],
    queryFn: ({ signal }) => apiGet<{ totals: Totals }>("/api/admin/overview", undefined, signal),
    staleTime: 30_000,
    refetchInterval: 60_000,
    retry: false,
  });
  const totals = overview.error ? undefined : overview.data?.totals;
  const choices: { label: string; key: keyof Totals; preset: Filters; icon?: typeof Desktop; color?: string }[] = [
    { label: labels.all, key: "devices", preset: {}, icon: Desktop },
    { label: t("online"), key: "online_devices", preset: { online: "true" }, color: "light-dark(#0ba98c, #2ecdb0)" },
    { label: t("offline"), key: "offline_devices", preset: { inspection: "offline" }, color: "light-dark(#8193b4, #8ca4cb)" },
    { label: t("noHeartbeat"), key: "no_heartbeat_devices", preset: { inspection: "unreported" }, color: "light-dark(#edac41, #fac371)" },
    { label: labels.unassigned, key: "unassigned_devices", preset: { owner_id: "0" }, icon: UserMinus },
    { label: t("fleetInspectionUngrouped"), key: "ungrouped_devices", preset: { inspection: "ungrouped" }, icon: FolderDashed },
    { label: t("fleetInspectionDisabled"), key: "disabled_devices", preset: { inspection: "disabled" }, icon: Prohibit },
  ];
  const options = choices.map((choice) => {
    const next = fleetPreset(filters, choice.preset);
    const active = Object.keys(filters).length === Object.keys(next).length &&
      Object.entries(next).every(([name, value]) => filters[name] === value);
    return { ...choice, next, active, count: totals?.[choice.key]?.toLocaleString(i18n.language) ?? "—" };
  });
  return (
    <>
      <div role="group" aria-label={labels.presets} className="inventory-presets mb-3 hidden flex-wrap gap-2 sm:flex">
        {options.map(({ label, key, icon: Icon, color, active, count, next }) => (
          <button type="button" key={key} aria-pressed={active} title={labels.presets}
            onClick={() => apply(next)}
            className="inline-flex min-h-9 items-center gap-2 rounded-lg border border-kumo-line bg-kumo-base px-3 text-sm hover:bg-kumo-tint aria-pressed:border-kumo-brand aria-pressed:bg-kumo-tint aria-pressed:text-kumo-brand">
            {Icon ? <Icon size={16} aria-hidden /> : <span aria-hidden className="size-2 rounded-full" style={{ background: color }} />}
            {label}
            <strong className="font-semibold tabular-nums">{count}</strong>
          </button>
        ))}
      </div>
      <select className="inventory-preset-select min-h-11 min-w-0 bg-kumo-base sm:hidden"
        aria-label={labels.presets} value={options.find(({ active }) => active)?.key ?? ""}
        onChange={(event) => {
          const choice = options.find(({ key }) => key === event.target.value);
          if (choice) apply(choice.next);
        }}>
        <option value="" disabled>{t("filters")}</option>
        {options.map(({ label, key, count }) => (
          <option key={key} value={key}>{label} · {count}</option>
        ))}
      </select>
    </>
  );
}

export function inventoryOwner(row: Record<string, unknown>, unassigned: string) {
  const id = row.owner_id ?? row.user_id;
  const account = typeof row.owner_name === "string" && row.owner_name.trim();
  const name = id === 0 ? unassigned : account || (id ? "#" + id : "—");
  return { id, name, secondary: account && id ? "#" + id : "" };
}

export function inventoryFilterButton(filter: (name: string, value: string) => void, narrow: string,
  field: string, id: unknown, name: string, label: string) {
  if (typeof id !== "number" || !validOwnerId(String(id))) return name;
  const hint = [narrow, label, name].join(" · ");
  return (
    <button type="button" aria-label={hint} title={hint} onClick={() => filter(field, String(id))}
      className="block max-w-36 truncate rounded text-left text-kumo-link hover:underline max-sm:min-h-11">
      {name}
    </button>
  );
}

export function inventoryColumns(language: string, t: (key: string) => string,
  zone: string | undefined, filter: (field: string, id: string) => void): ColumnDef[] {
  const labels = fleetLabels(language);
  return [
    {
      key: "id", label: labels.identity, render: (row) => {
        const name = String(row.alias || row.hostname || "—");
        return (
          <div className="w-full min-w-0 lg:min-w-32">
            <div title={[row.alias, row.hostname].filter(Boolean).join(" · ")} className="max-w-48 truncate font-medium">{name}</div>
            <PeerInfoDrawer row={row} scope="admin" compact />
          </div>
        );
      },
    },
    {
      key: "last_online_time", label: labels.heartbeat, render: (row) => {
        const presence = devicePresence(row.last_online_time, row.as_of);
        return (
          <div>
            <div className="flex flex-wrap items-center gap-1.5 text-xs font-medium">
              <span className={presence === "online" ? "text-kumo-success" : "text-kumo-subtle"}>{t(presence)}</span>
              {row.status !== 1 && <span className="rounded bg-kumo-tint px-1.5">{t("disabled")}</span>}
            </div>
            {presence !== "noHeartbeat" && <div className="mt-1 text-xs tabular-nums text-kumo-subtle">
              {formatUnixSeconds(row.last_online_time, zone)}
            </div>}
          </div>
        );
      },
    },
    {
      key: "owner_id", label: labels.owner, render: (row) => {
        const { id, name, secondary } = inventoryOwner(row, labels.unassigned);
        return (
          <div>
            {inventoryFilterButton(filter, labels.narrow, "owner_id", id, name, labels.owner)}
            {secondary && <span className="text-xs tabular-nums text-kumo-subtle">{secondary}</span>}
          </div>
        );
      },
    },
    {
      key: "group_id", label: t("targetDeviceGroup"),
      render: (row) => inventoryFilterButton(filter, labels.narrow, "group_id", row.group_id, deviceGroupName(row, t), t("targetDeviceGroup")),
    },
    { key: "os", label: t("deviceSystemColumn"), render: deviceSummaryColumns.find(({ key }) => key === "os")?.render },
    {
      key: "remote", label: labels.remote,
      render: (row) => <PeerQuickActions key={String(row.id)} row={row} scope="admin" compact />,
    },
  ];
}
