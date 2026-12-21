import { useId, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { apiGet } from "../lib/api";
import { getAuthSessionId } from "../lib/auth";
import { formatDateTime, formatUnixSeconds } from "../lib/dateFormat";
import { Button } from "@cloudflare/kumo/components/button";

interface Recent<T> {
  entries: T[];
  has_more: boolean;
}

interface PresenceEvent {
  id: number;
  observed_at: number;
  online: boolean;
}

interface ConnectionReport {
  id: number;
  created_at: string | null;
  close_time: number;
  end_status: "closed" | "active" | "unknown";
  peer_id: string;
  from_peer: string;
}

interface Activity {
  presence: Recent<PresenceEvent>;
  connections: Recent<ConnectionReport>;
}

const PERIOD_DAYS = [7, 30, 90];

export function DeviceActivity({ rowId, peerId, timeZone }: {
  rowId: number;
  peerId: string;
  timeZone?: string;
}) {
  const { t } = useTranslation();
  const timelineId = useId();
  const [expanded, setExpanded] = useState(false);
  const [days, setDays] = useState(PERIOD_DAYS[0]);
  const activity = useQuery({
    queryKey: ["device-activity", getAuthSessionId(), rowId, peerId, days],
    staleTime: 30_000,
    gcTime: 60_000,
    refetchOnWindowFocus: false,
    retry: false,
    queryFn: ({ signal }) => apiGet<Activity>(`/api/admin/peer/activity/${rowId}`, { days }, signal),
  });
  const data = activity.isSuccess ? activity.data : undefined;
  const presence = data?.presence;
  const connections = data?.connections;
  const canExpand = (presence?.entries.length ?? 0) > 1 || (connections?.entries.length ?? 0) > 1;

  return (
    <section className="grid min-w-0 gap-3 rounded-xl border border-kumo-line bg-kumo-base p-3 text-sm">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="mr-auto font-semibold">{t("deviceActivity")}</h3>
        {canExpand && (
          <Button type="button" className="max-sm:min-h-11" variant="secondary" size="sm"
            aria-expanded={expanded} aria-controls={timelineId} onClick={() => setExpanded(!expanded)}>
            {t(expanded ? "deviceHideTimeline" : "deviceShowTimeline")}
          </Button>
        )}
        <select
          aria-label={t("deviceActivityPeriod")}
          className="min-h-11 max-w-full rounded-md border border-kumo-line bg-kumo-base px-2 text-xs text-kumo-default focus-visible:outline-2 focus-visible:outline-kumo-brand sm:min-h-8"
          value={days}
          onChange={(event) => {
            setDays(Number(event.target.value));
            setExpanded(false);
          }}
        >
          {PERIOD_DAYS.map((period) => (
            <option key={period} value={period}>{t("deviceActivityDays", { count: period })}</option>
          ))}
        </select>
      </div>

      {activity.isPending && <p role="status" className="text-kumo-subtle">{t("loading")}</p>}
      {activity.isError && (
        <div role="alert" className="flex flex-wrap items-center gap-2">
          {t("operationFailed")}
          <Button type="button" variant="secondary" size="sm" disabled={activity.isFetching}
            onClick={() => void activity.refetch()}>{t("retryLoad")}</Button>
        </div>
      )}
      {presence && connections && (
        <>
          <div id={timelineId} className="grid min-w-0 gap-3">
            <section className="grid min-w-0 gap-1 border-t border-kumo-line pt-3">
              <h4 className="flex flex-wrap items-center gap-2 text-xs font-medium text-kumo-subtle">
                {t(expanded ? "auditConn" : "deviceLatestConnection")}
                <ActivityCount recent={connections} />
              </h4>
              {connections.entries.length === 0 && <p className="text-kumo-subtle">{t("deviceActivityNoConnections")}</p>}
              <ol className="divide-y divide-kumo-line">
                {connections.entries.slice(0, expanded ? undefined : 1).map((entry) => {
                  const incoming = entry.peer_id === peerId;
                  const otherId = (incoming ? entry.from_peer : entry.peer_id) || "—";
                  const end = entry.end_status === "closed"
                    ? t("deviceActivityEnded", { time: formatUnixSeconds(entry.close_time, timeZone) })
                    : t(entry.end_status === "active" ? "auditReportedActive" : "auditEndUnknown");
                  return (
                    <li key={entry.id} className="grid min-w-0 gap-1 py-1.5">
                      <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
                        <span className="min-w-0 break-all font-medium">
                          {t(incoming ? "deviceActivityFrom" : "deviceActivityTo", { id: otherId })}
                        </span>
                        <span className="text-xs tabular-nums text-kumo-subtle">{formatDateTime(entry.created_at, timeZone)}</span>
                      </div>
                      <span className="text-xs text-kumo-subtle">{end}</span>
                    </li>
                  );
                })}
              </ol>
              {expanded && connections.has_more && <p className="text-xs text-kumo-subtle">{t("deviceActivityMore", { count: connections.entries.length })}</p>}
            </section>

            <section className="grid min-w-0 gap-1 border-t border-kumo-line pt-3">
              <h4 className="flex flex-wrap items-center gap-2 text-xs font-medium text-kumo-subtle">
                {t(expanded ? "deviceActivityPresence" : "deviceLatestPresence")}
                <ActivityCount recent={presence} />
              </h4>
              {presence.entries.length === 0 && <p className="text-kumo-subtle">{t("deviceActivityNoPresence")}</p>}
              <ol className="divide-y divide-kumo-line">
                {presence.entries.slice(0, expanded ? undefined : 1).map((entry) => (
                  <li key={entry.id} className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1 py-1.5">
                    <span className="font-medium">{t(entry.online ? "online" : "deviceActivityTimeout")}</span>
                    <span className="text-xs tabular-nums text-kumo-subtle">{formatUnixSeconds(entry.observed_at, timeZone)}</span>
                  </li>
                ))}
              </ol>
              {expanded && presence.has_more && <p className="text-xs text-kumo-subtle">{t("deviceActivityMore", { count: presence.entries.length })}</p>}
              {presence.entries.length > 0 && <p className="text-xs leading-5 text-kumo-subtle">{t("deviceActivityPresenceHint")}</p>}
            </section>
          </div>
        </>
      )}
    </section>
  );
}

function ActivityCount({ recent }: { recent: Recent<unknown> }) {
  return (
    <span className="rounded-full bg-kumo-tint px-2 py-0.5 tabular-nums text-kumo-default">
      {recent.entries.length}{recent.has_more ? "+" : ""}
    </span>
  );
}
