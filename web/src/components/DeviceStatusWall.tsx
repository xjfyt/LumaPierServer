import { useTranslation } from "react-i18next";
import { Button } from "@cloudflare/kumo/components/button";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { CopySimple } from "@phosphor-icons/react";
import { DeviceSystemIcon, deviceGroupName } from "./DeviceSummary";
import { copyToClipboard } from "../lib/clipboard";
import { devicePresence, type DevicePresence } from "../lib/devicePresence";
import { formatDateTime, formatUnixSeconds } from "../lib/dateFormat";
import type { ColumnDef } from "../resource/types";

export function DeviceStatusWall({ rows, renderIdentity, renderWatch, updatedAt, timeZone }: {
  rows: Record<string, unknown>[];
  renderIdentity?: ColumnDef["render"];
  renderWatch?: ColumnDef["render"];
  updatedAt: number;
  timeZone?: string;
}) {
  const { t } = useTranslation();
  const toast = useKumoToastManager();
  const copy = async (id: string) => {
    const copied = await copyToClipboard(id);
    toast.add({ title: t(copied ? "copied" : "manualCopy"), variant: copied ? "success" : "error" });
  };
  const counts: Record<DevicePresence, number> = { online: 0, offline: 0, noHeartbeat: 0 };
  const devices = rows.map((row) => {
    const presence = devicePresence(row.last_online_time, row.as_of);
    counts[presence]++;
    return { row, presence };
  });

  return (
    <section className="p-4 sm:p-5" aria-label={t("deviceWall")}>
      <header className="mb-4 flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="text-sm font-semibold tabular-nums">
            {t("pagePresence", { online: counts.online, offline: counts.offline, unknown: counts.noHeartbeat })}
          </h2>
          <p className="mt-1 text-xs leading-5 text-kumo-subtle">{t("heartbeatWindow")}</p>
        </div>
        {updatedAt > 0 && (
          <p className="text-xs tabular-nums text-kumo-subtle">
            {t("updatedAt")} {formatDateTime(new Date(updatedAt), timeZone)}
          </p>
        )}
      </header>
      <ul className="grid gap-3 [grid-template-columns:repeat(auto-fit,minmax(min(100%,16rem),1fr))]">
        {devices.map(({ row, presence }) => {
          const name = String(row.alias || row.hostname || row.id || t("unknownDevice"));
          const online = presence === "online";
          return (
            <li key={String(row.row_id ?? row.id)} className="min-w-0 rounded-lg border border-kumo-line p-4">
              <div className="flex items-center justify-between gap-3">
                <div className="flex min-w-0 items-center gap-2.5">
                  <DeviceSystemIcon os={row.os} />
                  <h3 className="truncate text-sm font-semibold" title={name}>{name}</h3>
                </div>
                <span className={`shrink-0 rounded-md px-2 py-1 text-xs font-medium ${online
                  ? "bg-kumo-success-tint text-kumo-success"
                  : "bg-kumo-tint text-kumo-subtle"}`}>
                  {t(presence)}
                </span>
              </div>
              <div className="mt-1 flex flex-wrap items-center gap-1">
                {renderIdentity?.(row, t) ?? String(row.id ?? "—")}
                {Boolean(row.id) && (
                  <Button variant="ghost" size="sm" onClick={() => void copy(String(row.id))}
                    title={t("copy")} aria-label={`${t("copy")} ${t("deviceId")} ${row.id}`}>
                    <CopySimple size={15} aria-hidden />
                  </Button>
                )}
                {renderWatch?.(row, t)}
              </div>
              <dl className="mt-2 space-y-1 border-t border-kumo-line pt-3 text-xs leading-5">
                {[
                  ...(row.status === 1 || row.status === 2
                    ? [[t("deviceAccessState"), t(row.status === 1 ? "enabled" : "disabled")]] : []),
                  [t("os"), String(row.os || "—")],
                  [t("version"), String(row.version || "—")],
                  [t("targetDeviceGroup"), deviceGroupName(row, t)],
                  [t("lastHeartbeatAt"), presence === "noHeartbeat" ? "—" : formatUnixSeconds(row.last_online_time, timeZone)],
                ].map(([label, value]) => (
                  <div key={label} className="flex justify-between gap-3">
                    <dt className="shrink-0 text-kumo-subtle">{label}</dt>
                    <dd className="truncate tabular-nums" title={value}>{value}</dd>
                  </div>
                ))}
              </dl>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
