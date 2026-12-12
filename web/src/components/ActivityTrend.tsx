import { useId, useState } from "react";
import { CaretDown, ChartBar } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

const metrics = [
  ["sessions", "activitySessions"],
  ["controllers", "activityControllers"],
  ["devices", "activityDevices"],
  ["logins", "activityLogins"],
] as const;
type Metric = typeof metrics[number][0];
export type DailyActivity = { day: string } & Record<Metric, number>;

export function ActivityTrend({ days, auditTimeZone }: { days?: DailyActivity[]; auditTimeZone?: string }) {
  const { t, i18n } = useTranslation();
  const [metric, setMetric] = useState<Metric>("sessions");
  const chartId = useId();
  if (!days?.length) return null;
  const latest = days[days.length - 1];
  const max = Math.max(1, ...days.map((day) => day[metric]));
  const format = new Intl.NumberFormat(i18n.language);
  const active = metrics.find(([key]) => key === metric) ?? metrics[0];
  const login = metric === "logins";
  return (
    <details open className="admin-surface group border border-kumo-line p-4 sm:p-5">
      <summary className="flex cursor-pointer list-none flex-wrap items-center gap-2">
        <ChartBar className="text-kumo-brand" size={20} aria-hidden />
        <h2 className="font-semibold">{t("activityTrend")}</h2>
        <span className="text-xs tabular-nums text-kumo-subtle">{days[0].day} – {latest.day}</span>
        <CaretDown className="ml-auto group-open:rotate-180" size={16} aria-hidden />
      </summary>
      <p className="mt-2 text-xs leading-5 text-kumo-subtle">{t("activityHint")}</p>
      <div className="mt-4 grid gap-5 lg:grid-cols-[15rem_minmax(0,1fr)]">
        <div role="group" aria-label={t("activityTrend")} className="grid grid-cols-2 gap-2 lg:grid-cols-1">
          {metrics.map(([key, label]) => (
            <button key={key} type="button" aria-pressed={metric === key} aria-controls={chartId}
              className={`flex min-h-10 items-center justify-between gap-2 rounded-lg border px-3 py-2 text-left text-sm
                ${metric === key ? "border-kumo-brand bg-kumo-tint font-medium text-kumo-brand" : "border-kumo-line hover:bg-kumo-tint"}`}
              onClick={() => setMetric(key)}>
              {t(label)}
              <span className="font-semibold tabular-nums"><span className="sr-only">{latest.day} </span>{format.format(latest[key])}</span>
            </button>
          ))}
        </div>
        <div id={chartId} aria-live="polite" className="min-w-0">
          <p className="text-sm font-medium">{t(active[1])}</p>
          <ol className="mt-3 flex items-end text-center text-[11px] tabular-nums sm:text-xs">
            {days.map((day) => {
              const bar = <>
                <div className="flex h-32 flex-col-reverse items-center gap-1 border-b border-kumo-line">
                  <div aria-hidden className={`w-3/5 max-w-12 rounded-t-md bg-kumo-brand ${day === latest ? "" : "opacity-70"}`}
                    style={{ height: `${day[metric] / max * 76}%` }} />
                  <span className="max-w-full break-all font-medium">{format.format(day[metric])}</span>
                </div>
                <time dateTime={day.day} className={`mt-2 block ${day === latest ? "font-semibold" : "text-kumo-subtle"}`}>
                  <span className="sr-only">{day.day.slice(0, 5)}</span>{day.day.slice(5).replace("-", "/")}
                </time>
              </>;
              return (
                <li key={day.day} className="min-w-0 flex-1" title={day.day}>
                  {auditTimeZone ? (
                    <Link className="block rounded text-kumo-link hover:bg-kumo-tint"
                      aria-label={`${day.day} · ${t(active[1])} ${format.format(day[metric])} · ${t(login ? "loginLogs" : "auditConn")}`}
                      to={{ pathname: login ? "/login_log" : "/audit_conn",
                        search: new URLSearchParams({ from: day.day, to: day.day }).toString() }}>
                      {bar}
                    </Link>
                  ) : bar}
                </li>
              );
            })}
          </ol>
          {auditTimeZone && (
            <p className="mt-3 text-xs leading-5 text-kumo-subtle">{t("activityAuditHint", { timeZone: auditTimeZone })}</p>
          )}
        </div>
      </div>
    </details>
  );
}
