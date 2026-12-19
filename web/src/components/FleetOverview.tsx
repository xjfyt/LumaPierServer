import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";
import { ArrowRight, CaretRight, ClockClockwise, FolderDashed, Prohibit, Star } from "@phosphor-icons/react";

export interface FleetTotals {
  devices: number;
  online_devices: number;
  offline_devices?: number;
  no_heartbeat_devices?: number;
  stale_devices?: number;
  disabled_devices?: number;
  ungrouped_devices?: number;
}

export function presenceSegments(totals: FleetTotals) {
  const { devices, online_devices: online, offline_devices: offline, no_heartbeat_devices: unknown } = totals;
  if (offline == null || unknown == null || online + offline + unknown !== devices) return null;
  return [
    { key: "online", count: online, to: "/peers?online=true", color: "var(--fleet-online)" },
    { key: "offline", count: offline, to: "/peers?inspection=offline", color: "var(--fleet-offline)" },
    { key: "noHeartbeat", count: unknown, to: "/peers?inspection=unreported", color: "var(--fleet-unreported)" },
  ];
}

export function FleetPresence({ totals }: { totals: FleetTotals }) {
  const { t, i18n } = useTranslation();
  const segments = presenceSegments(totals);
  if (!segments) return (
    <section className="admin-surface min-w-0 space-y-3 border border-kumo-line p-5">
      <h2 className="font-semibold">{t("opsFleet")}</h2>
      <Link to="/peers?online=true" className="text-sm text-kumo-link hover:underline">
        {t("opsOnlineDevices", { count: totals.online_devices })}
      </Link>
      <p className="text-sm text-kumo-subtle">{t("opsLegacy")}</p>
    </section>
  );
  const rate = totals.devices ? totals.online_devices / totals.devices : null;
  const fraction = new Intl.NumberFormat(i18n.language, { style: "percent", maximumFractionDigits: 1 });
  return (
    <section className="admin-surface fleet-presence flex min-w-0 flex-col border border-kumo-line p-4 sm:p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-semibold">{t("opsFleet")}</h2>
        <Link className="ops-link" to="/peers?view=wall">{t("opsWall")}<ArrowRight size={15} aria-hidden /></Link>
      </div>
      <div className="fleet-body">
        <div className="fleet-ring">
          <svg aria-hidden viewBox="0 0 120 120" fill="none" strokeWidth="11">
            <circle cx="60" cy="60" r="53" stroke="var(--console-mute)" />
            {totals.devices > 0 && segments.map(({ key, count, color }, index) => {
              if (count === 0) return null;
              const start = segments.slice(0, index).reduce((n, part) => n + part.count, 0) / totals.devices * 100;
              const length = count / totals.devices * 100;
              const gap = count === totals.devices ? 0 : Math.min(length / 3, .65);
              return (
                <circle key={key} cx="60" cy="60" r="53" pathLength="100" stroke={color} transform="rotate(-90 60 60)"
                  strokeDasharray={`${length - gap} ${100 - length + gap}`} strokeDashoffset={-start - gap / 2} />
              );
            })}
          </svg>
          <div>
            <strong>{rate == null ? "—" : fraction.format(rate)}</strong>
            <span>{t("opsRate")}</span>
          </div>
        </div>
        <ul className="w-full text-sm">
          {segments.map(({ key, count, to, color }) => (
            <li key={key}>
              <Link to={to} className="fleet-jump">
                <span className="size-2.5 shrink-0 rounded-full" style={{ background: color }} />
                <span className="flex-1">{t(key)}</span>
                <strong>{count.toLocaleString(i18n.language)}</strong>
                <CaretRight size={13} aria-hidden />
              </Link>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

export function FleetChecks({ totals }: { totals: FleetTotals }) {
  const { t, i18n } = useTranslation();
  const items = [
    ["stale", "fleetInspectionStale", totals.stale_devices, ClockClockwise, "amber"],
    ["disabled", "fleetInspectionDisabled", totals.disabled_devices, Prohibit, "rose"],
    ["ungrouped", "fleetInspectionUngrouped", totals.ungrouped_devices, FolderDashed, "blue"],
  ] as const;
  if (items.some(([, , count]) => count == null)) return null;
  return (
    <section className="admin-surface min-w-0 border border-kumo-line p-4 sm:p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-semibold">{t("fleetInspection")}</h2>
        <Link className="ops-link" to="/peers?view=watch"><Star size={16} aria-hidden />{t("deviceWatchWall")}</Link>
      </div>
      <ul className="mt-3 divide-y divide-kumo-line text-sm">
        {items.map(([key, label, count, Icon, color]) => (
          <li key={key}>
            <Link to={`/peers?inspection=${key}`} className="fleet-jump min-h-14">
              <span className="ops-icon" data-color={color}><Icon size={18} aria-hidden /></span>
              <span className="flex-1">{t(label)}</span>
              <strong>{count?.toLocaleString(i18n.language)}</strong>
              <CaretRight size={14} aria-hidden />
            </Link>
          </li>
        ))}
      </ul>
      <div className="mt-2 flex flex-wrap items-center justify-between gap-x-2">
        <span className="text-xs text-kumo-subtle">{t("opsInspectionHint")}</span>
        <Link to="/device_groups" className="ops-link">{t("deviceGroups")}<ArrowRight size={14} aria-hidden /></Link>
      </div>
    </section>
  );
}
