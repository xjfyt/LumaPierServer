import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@cloudflare/kumo/components/button";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { ArrowsClockwise, CopySimple, LockSimple, Pulse } from "@phosphor-icons/react";
import { DeviceSystemIcon, deviceGroupName } from "./DeviceSummary";
import { copyToClipboard } from "../lib/clipboard";
import { devicePresence, type DevicePresence } from "../lib/devicePresence";
import { formatDateTime, formatUnixSeconds } from "../lib/dateFormat";
import type { ColumnDef } from "../resource/types";
import "./DeviceStatusWall.css";

const pageFilters = ["all", "online", "offline", "noHeartbeat"] as const;

export function DeviceStatusWall({ rows, renderIdentity, renderWatch, renderRemote, updatedAt, timeZone }: {
  rows: Record<string, unknown>[];
  renderIdentity?: ColumnDef["render"];
  renderWatch?: ColumnDef["render"];
  renderRemote?: ColumnDef["render"];
  updatedAt: number;
  timeZone?: string;
}) {
  const { t } = useTranslation();
  const toast = useKumoToastManager();
  const [filter, setFilter] = useState<DevicePresence | "all">("all");
  const allButton = useRef<HTMLButtonElement>(null);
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
    <section className="device-wall p-3 sm:p-5" aria-label={t("deviceWall")}>
      <header className="mb-4 flex flex-wrap items-center justify-between gap-2">
        <h2 className="sr-only">
          {t("pagePresence", { online: counts.online, offline: counts.offline, unknown: counts.noHeartbeat })}
        </h2>
        <div role="group" aria-label={t("wallPageFilter")} className="wall-filters">
          {pageFilters.map((key) => (
            <button key={key} type="button" ref={key === "all" ? allButton : undefined}
              aria-pressed={filter === key} onClick={() => setFilter(key)}
              className="inline-flex items-center justify-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs font-medium">
              {key !== "all" && <span className="wall-dot" data-state={key} aria-hidden />}
              {t(key === "all" ? "wallPageAll" : key)}
              <span className="font-semibold tabular-nums">{key === "all" ? rows.length : counts[key]}</span>
            </button>
          ))}
        </div>
        {updatedAt > 0 && (
          <p className="flex items-center gap-1.5 text-xs tabular-nums text-kumo-subtle">
            <ArrowsClockwise size={15} aria-hidden />
            {t("updatedAt")} {formatDateTime(new Date(updatedAt), timeZone)}
          </p>
        )}
        <p className="w-full text-xs leading-5 text-kumo-subtle">{t("heartbeatWindow")}</p>
      </header>
      {filter !== "all" && counts[filter] === 0 && (
        <div className="grid justify-items-center gap-2 rounded-xl border border-dashed border-kumo-line px-3 py-6 text-center">
          <p role="status" className="text-sm text-kumo-subtle">{t("wallPageEmpty")}</p>
          <Button type="button" variant="secondary" className="h-auto whitespace-normal" onClick={() => {
            setFilter("all");
            allButton.current?.focus();
          }}>
            {t("wallPageReset")}
          </Button>
        </div>
      )}
      <ul className="grid gap-3 [grid-template-columns:repeat(auto-fill,minmax(min(100%,16rem),1fr))]">
        {devices.map(({ row, presence }) => {
          const name = String(row.alias || row.hostname || row.id || t("unknownDevice"));
          const heartbeat = presence === "noHeartbeat" ? "—" : formatUnixSeconds(row.last_online_time, timeZone);
          return (
            <li key={String(row.row_id ?? row.id)} data-excluded={filter !== "all" && filter !== presence}
              className="wall-card flex min-w-0 flex-col rounded-[14px] border border-kumo-line bg-kumo-base p-3.5">
              <div className="flex items-center gap-2.5">
                <span className="grid size-9 shrink-0 place-items-center rounded-[10px] bg-kumo-tint">
                  <DeviceSystemIcon os={row.os} />
                </span>
                <h3 className="min-w-0 flex-1 truncate text-sm font-semibold" title={name}>{name}</h3>
                <span className="wall-state" data-state={presence}>
                  <span className="wall-dot" data-state={presence} aria-hidden />
                  {t(presence)}
                </span>
              </div>
              <div className="wall-actions mt-1 flex min-h-9 items-center gap-0.5">
                <div className="wall-identity min-w-0 text-sm tabular-nums" title={String(row.id ?? "")}>
                  {renderIdentity?.(row, t) ?? String(row.id ?? "—")}
                </div>
                {Boolean(row.id) && (
                  <Button type="button" variant="ghost" size="sm" className="shrink-0 text-kumo-subtle"
                    onClick={() => void copy(String(row.id))}
                    title={t("copy")} aria-label={`${t("copy")} ${t("deviceId")} ${row.id}`}>
                    <CopySimple size={15} aria-hidden />
                  </Button>
                )}
                {renderWatch && <div className="wall-watch ml-auto shrink-0">{renderWatch(row, t)}</div>}
              </div>
              <dl className="mt-1.5 flex-1 space-y-1.5 border-t border-kumo-line pt-3 text-xs leading-5">
                {[
                  [t("os"), String(row.os || "—")],
                  [t("version"), String(row.version || "—")],
                  [t("targetDeviceGroup"), deviceGroupName(row, t)],
                ].map(([label, value]) => (
                  <div key={label} className="flex justify-between gap-2">
                    <dt className="max-w-1/2 shrink-0 text-kumo-subtle">{label}</dt>
                    <dd className="min-w-0 truncate text-right tabular-nums" title={value}>{value}</dd>
                  </div>
                ))}
                {(row.status === 1 || row.status === 2) && (
                  <div className="flex flex-wrap justify-between gap-x-2">
                    <dt className="text-kumo-subtle">{t("deviceAccessState")}</dt>
                    <dd className={row.status === 2 ? "flex items-center gap-1 font-medium text-kumo-danger" : ""}>
                      {row.status === 2 && <LockSimple size={14} aria-hidden />}
                      {t(row.status === 2 ? "disabled" : "enabled")}
                    </dd>
                  </div>
                )}
              </dl>
              <p className="mt-3 flex flex-wrap items-center justify-between gap-x-1.5 rounded-lg bg-kumo-elevated px-2.5 py-2 text-xs tabular-nums text-kumo-subtle"
                title={t("lastHeartbeatAt")}>
                <span className="sr-only">{t("lastHeartbeatAt")}</span>
                <span className="inline-flex items-center gap-1" aria-hidden>
                  <Pulse size={16} />{t("wallHeartbeat")}
                </span>
                {heartbeat}
              </p>
              {renderRemote && <div className="mt-3">{renderRemote(row, t)}</div>}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
