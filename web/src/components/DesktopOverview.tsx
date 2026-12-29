import { useTranslation } from "react-i18next";

export interface DesktopSnapshot {
  online_devices: number;
  active_sessions: number;
  watch_sessions: number;
  used_slots: number;
  slot_limit: number;
}

function validSnapshot(data: DesktopSnapshot | null): data is DesktopSnapshot {
  if (!data) return false;
  const { online_devices, active_sessions, watch_sessions, used_slots, slot_limit } = data;
  return [online_devices, active_sessions, watch_sessions, used_slots, slot_limit]
    .every((count) => Number.isSafeInteger(count) && count >= 0)
    && watch_sessions <= active_sessions && active_sessions <= used_slots
    && used_slots <= slot_limit && slot_limit > 0;
}

export function DesktopOverview({ snapshot }: { snapshot?: DesktopSnapshot | null }) {
  const { t, i18n } = useTranslation();
  // Servers predating desktop counters omit the field. A failed read returns null.
  if (snapshot === undefined) return null;
  const format = (value: number) => value.toLocaleString(i18n.language);
  const metrics = validSnapshot(snapshot) ? [
    ["opsDesktopOnline", format(snapshot.online_devices)],
    ["opsDesktopActive", format(snapshot.active_sessions)],
    ["opsDesktopWatch", format(snapshot.watch_sessions)],
    ["opsDesktopSlots", `${format(snapshot.used_slots)} / ${format(snapshot.slot_limit)}`],
  ] : null;
  return (
    <section aria-label={t("opsDesktop")} className="admin-surface min-w-0 border border-kumo-line px-4 py-3 sm:px-5">
      <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
        <h2 className="font-semibold">{t("opsDesktop")}</h2>
        <p className="text-xs leading-5 text-kumo-subtle">{t("opsDesktopSource")}</p>
      </div>
      {metrics ? (
        <>
          <dl className="my-3 grid grid-cols-2 gap-3 lg:grid-cols-4">
            {metrics.map(([label, value]) => (
              <div key={label} className="min-w-0 [overflow-wrap:anywhere]">
                <dt className="text-sm text-kumo-subtle">{t(label)}</dt>
                <dd className="text-xl font-semibold tabular-nums">{value}</dd>
              </div>
            ))}
          </dl>
          <p className="text-xs leading-5 text-kumo-subtle">{t("opsDesktopHint")}</p>
        </>
      ) : <p className="mt-2 text-sm text-kumo-subtle">{t("opsDesktopUnavailable")}</p>}
    </section>
  );
}
