import { useId, useState, type KeyboardEvent } from "react";
import { CaretDown, DownloadSimple, Table as TableIcon } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";
import { activityCsv, activityLine, activityMetrics, activityScale, activitySummary, validActivityDays, type DailyActivity, type Metric } from "../lib/activitySeries";
import { TableScrollRegion } from "./TableScrollRegion";
import "./ActivityTrend.css";

export type { DailyActivity };
type Range = 7 | 30;
type TrendProps = {
  days?: DailyActivity[];
  auditTimeZone?: string;
  range?: Range;
  changeRange?: (range: Range) => void;
  pending?: boolean;
};

function dayPath(day: string, login: boolean) {
  return {
    pathname: login ? "/login_log" : "/audit_conn",
    search: new URLSearchParams({ from: day, to: day }).toString(),
  };
}

function download(csv: string, name: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([csv], { type: "text/csv;charset=utf-8" }));
  link.download = name;
  document.body.appendChild(link);
  link.click();
  link.remove();
  URL.revokeObjectURL(link.href);
}

export function ActivityTrend({ days, auditTimeZone, range = 7, changeRange, pending }: TrendProps) {
  const { t, i18n } = useTranslation();
  const [metric, setMetric] = useState<Metric>("sessions");
  const chartId = useId();
  if (!changeRange && !days?.length) return null;
  if (!validActivityDays(days)) {
    return (
      <section className="admin-surface min-w-0 border border-kumo-line p-4 sm:p-5">
        <h2 className="font-semibold">{t("activityTrend")}</h2>
        <p role="status" className="mt-3 text-sm text-kumo-warning">{t("trendInvalid")}</p>
        {changeRange && <button type="button" className="ops-link mt-3 min-h-9" onClick={() => changeRange(range)}>
          {t("retryLoad")}
        </button>}
      </section>
    );
  }
  const latest = days[days.length - 1];
  const format = new Intl.NumberFormat(i18n.language);
  const headers = [t("trendDate"), ...activityMetrics.map(([, key]) => t(key))];
  // An old server may silently ignore days=30. Never export a shorter period
  // under the requested range, even if its values are otherwise valid.
  const mismatch = changeRange && days.length !== range;
  const csv = mismatch ? null : activityCsv(days, headers);
  const { total, peak, average } = activitySummary(days, metric);
  return (
    <section className="admin-surface min-w-0 border border-kumo-line p-4 sm:p-5" aria-busy={pending}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-semibold">{t("activityTrend")}</h2>
        <div className="flex items-center gap-2">
          {changeRange && (
            <div role="group" className="trend-range" aria-label={t("trendRange")}>
              {([7, 30] as const).map((n) => (
                <button key={n} type="button" aria-pressed={(pending ? range : days.length) === n} onClick={() => changeRange(n)}>
                  {t("trendDays", { days: n })}
                </button>
              ))}
            </div>
          )}
          <button type="button" title={t("trendExport")} aria-label={t("trendExport")}
            disabled={!csv || pending} className="trend-export"
            onClick={() => csv && download(csv, `activity-${days[0].day}-${latest.day}.csv`)}>
            <DownloadSimple size={17} aria-hidden />
          </button>
        </div>
      </div>
      {mismatch && !pending && <p className="mt-2 text-sm text-kumo-warning" role="status">
        {t("trendMismatch", { requested: range, actual: days.length })}
      </p>}
      <div role="group" aria-label={t("activityTrend")} className="trend-metrics">
        {activityMetrics.map(([key, label]) => (
          <button key={key} type="button" aria-pressed={metric === key} aria-controls={chartId}
            onClick={() => setMetric(key)}>{t(label)}</button>
        ))}
      </div>
      {pending && <span role="status" className="sr-only">{t("loading")}</span>}
      <div id={chartId} className={pending ? "opacity-50" : undefined}>
        <DailyChart days={days} metric={metric} linkDays={!!auditTimeZone && !pending} />
        <div className="flex flex-wrap items-baseline gap-x-5 gap-y-1 text-xs leading-5 tabular-nums text-kumo-subtle" aria-live="polite">
          {total != null && <span>{t("trendTotal")} <strong className="text-kumo-default">{format.format(total)}</strong></span>}
          <span>{t("trendAverage")} <strong className="text-kumo-default">
            {average.toLocaleString(i18n.language, { maximumFractionDigits: 2 })}
          </strong></span>
          {peak && <span>
            {t("trendPeak")} <strong className="text-kumo-default">{format.format(peak[metric])}</strong>
            {" · "}
            {auditTimeZone && !pending
              ? <Link className="text-kumo-link hover:underline" to={dayPath(peak.day, metric === "logins")}>
                <time dateTime={peak.day}>{peak.day}</time>
              </Link>
              : <time dateTime={peak.day}>{peak.day}</time>}
          </span>}
        </div>
      </div>
      <details className="group mt-3 text-xs text-kumo-subtle">
        <summary className="flex cursor-pointer list-none flex-wrap items-center gap-2 rounded py-1">
          <TableIcon size={15} aria-hidden />
          <span>{t("trendTable")}</span>
          <CaretDown className="group-open:rotate-180" size={13} aria-hidden />
          <span className="ml-auto tabular-nums">{days[0].day} – {latest.day}</span>
        </summary>
        <p className="my-2 leading-5">{t("activityHint")} {auditTimeZone && t("activityAuditHint", { timeZone: auditTimeZone })}</p>
        <TableScrollRegion label={t("trendTable")} className="max-h-72 rounded-lg border border-kumo-line">
          <table className="w-full whitespace-nowrap text-right tabular-nums text-kumo-default [&_td]:p-2 [&_th]:p-2">
            <thead className="sticky top-0"><tr>{headers.map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
            <tbody>{days.map((day) => (
              <tr key={day.day}>
                <th scope="row" className="font-normal">{day.day}</th>
                {activityMetrics.map(([key, label]) => (
                  <td key={key}>{auditTimeZone && !pending ? (
                    <Link to={dayPath(day.day, key === "logins")} className="inline-block min-w-8 rounded px-1 py-1 text-kumo-link hover:underline"
                      aria-label={`${day.day} · ${t(label)} ${format.format(day[key])}`}>{format.format(day[key])}</Link>
                  ) : format.format(day[key])}</td>
                ))}
              </tr>
            ))}</tbody>
          </table>
        </TableScrollRegion>
      </details>
    </section>
  );
}

function moveDay(e: KeyboardEvent<HTMLAnchorElement>) {
  const link = e.currentTarget;
  const days = link.closest("ol")?.querySelectorAll("a");
  if (!days || e.altKey || e.metaKey || e.ctrlKey || e.shiftKey) return;
  const current = Array.from(days).indexOf(link);
  const next = { ArrowLeft: current - 1, ArrowRight: current + 1, Home: 0, End: days.length - 1 }[e.key];
  if (typeof next !== "number") return;
  e.preventDefault();
  days[Math.min(days.length - 1, Math.max(0, next))].focus();
}

function DailyChart({ days, metric, linkDays }: { days: DailyActivity[]; metric: Metric; linkDays: boolean }) {
  const { t, i18n } = useTranslation();
  const fill = useId();
  const format = new Intl.NumberFormat(i18n.language);
  const scaleLabel = new Intl.NumberFormat(i18n.language, { notation: "compact", maximumFractionDigits: 1 });
  const values = days.map((d) => d[metric]);
  const scale = activityScale(Math.max(...values));
  const line = activityLine(values, scale);
  const inset = 50 / days.length;
  const label = t(activityMetrics.find(([key]) => key === metric)![1]);
  return (
    <div className="daily-chart" aria-label={label} role="group">
      {[4,3,2,1,0].map((step) => (
        <div key={step} aria-hidden className="trend-gridline" style={{ bottom: step * 25 + "%" }}>
          <span>{scaleLabel.format(scale * step / 4)}</span>
        </div>
      ))}
      <svg aria-hidden viewBox="0 0 100 100" preserveAspectRatio="none" className="absolute inset-0 size-full overflow-visible">
        <defs><linearGradient id={fill} x1="0" x2="0" y1="0" y2="1">
          <stop offset="0" stopColor="currentColor" stopOpacity=".23" />
          <stop offset="1" stopColor="currentColor" stopOpacity=".015" />
        </linearGradient></defs>
        <path d={`${line} L${100-inset},100 L${inset},100 Z`} fill={`url(#${fill})`} />
        <path d={line} fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" vectorEffect="non-scaling-stroke" />
      </svg>
      <ol className="absolute inset-0 flex">
        {days.map((day, index) => {
          const value = format.format(values[index]);
          const x = (index + 0.5) / days.length;
          const showDate = days.length <= 7 || index % 5 === 0 || index === days.length - 1;
          const height = values[index] / scale * 100;
          const body = <>
            <span aria-hidden className="trend-dot" data-hidden={days.length > 7 && index !== days.length - 1}
              style={{ bottom: height + "%" }} />
            <span className="trend-value" data-edge={x < .3 ? "start" : x > .7 ? "end" : undefined}
              style={{ bottom: Math.min(76, height) + "%" }}>
              <time dateTime={day.day}>{day.day}</time>
              <strong>{value}</strong>
            </span>
            {showDate && <time dateTime={day.day} className="trend-day" data-minor={index % 2 !== 0 && index !== days.length - 1}>
              {day.day.slice(5).replace("-", "/")}
            </time>}
          </>;
          return (
            <li key={day.day} className="relative min-w-0 flex-1">
              {linkDays ? (
                <Link to={dayPath(day.day, metric === "logins")} onKeyDown={moveDay} tabIndex={index === days.length - 1 ? 0 : -1}
                  className="block h-full rounded" aria-label={`${day.day} · ${label} ${value} · ${t(metric === "logins" ? "loginLogs" : "auditConn")}`}>{body}</Link>
              ) : body}
            </li>
          );
        })}
      </ol>
    </div>
  );
}
