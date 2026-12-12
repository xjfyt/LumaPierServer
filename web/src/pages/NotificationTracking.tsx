import { useEffect, type RefObject } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Badge } from "@cloudflare/kumo/components/badge";
import { Button } from "@cloudflare/kumo/components/button";
import { Input } from "@cloudflare/kumo/components/input";
import { Table } from "@cloudflare/kumo/components/table";
import { TableScrollRegion } from "../components/TableScrollRegion";
import { TableState } from "../components/TableState";
import { RolePager as Pager, pageSize } from "../features/roles/RoleControls";
import { apiGet } from "../lib/api";
import { usePublicAdminConfig } from "../lib/adminTitle";
import { getAuthSessionId } from "../lib/auth";
import { formatDateTime, formatUnixSeconds } from "../lib/dateFormat";
import { deliveryStates, summarizeDelivery, validRuleFilter, type DeliverySummary } from "../lib/notificationDelivery";

export interface DeliveryFilters {
  rule: string;
  status: string;
  page: number;
}

export function NotificationTracking({ panel, filters, setFilters }: {
  panel: RefObject<HTMLElement | null>;
  filters: DeliveryFilters;
  setFilters: (filters: DeliveryFilters) => void;
}) {
  const { t } = useTranslation();
  const timeZone = usePublicAdminConfig().data?.timezone?.trim() || undefined;
  const { rule, status, page } = filters;
  const valid = validRuleFilter(rule);
  const deliveries = useQuery({
    queryKey: ["webhook-deliveries", getAuthSessionId(), filters],
    enabled: valid,
    queryFn: async ({ signal }) => {
      const result = await apiGet<{ list: DeliverySummary[]; total: number }>("/api/admin/webhook/deliveries", {
        page, page_size: pageSize, summary: true, status: status || undefined, subscription_id: rule || undefined,
      }, signal);
      if (result.list.some((row) => (status && row.status !== status) || (rule && row.subscription_id !== Number(rule)))) {
        throw new Error("Unsupported delivery filter");
      }
      return { list: result.list.map(summarizeDelivery), total: result.total };
    },
  });
  const total = deliveries.data?.total;
  useEffect(() => {
    if (total === undefined) return;
    const last = Math.max(1, Math.ceil(total / pageSize));
    if (page > last) setFilters({ ...filters, page: last });
  }, [total, page, filters, setFilters]);

  return (
    <section ref={panel} tabIndex={-1} aria-labelledby="delivery-title"
      className="scroll-mt-4 rounded-lg border border-kumo-line bg-kumo-elevated outline-none">
      <div className="grid gap-3 border-b border-kumo-line px-4 py-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 id="delivery-title" className="text-base font-semibold">{t("notificationDeliveries")}</h2>
          <Button size="sm" variant="secondary" disabled={!valid || deliveries.isFetching}
            onClick={() => void deliveries.refetch()}>{t("refresh")}</Button>
        </div>
        <div className="flex flex-wrap items-end gap-3">
          <Input className="w-full min-w-0" label={t("deliveryRuleNumber")} inputMode="numeric"
            placeholder={t("all")} value={rule}
            onChange={(event) => setFilters({ ...filters, rule: event.target.value.trim(), page: 1 })} />
          <label className="grid min-w-0 gap-1.5 text-sm font-medium">
            {t("status")}
            <select value={status} className="min-h-9 rounded-lg border border-kumo-line bg-kumo-base px-2 text-sm"
              onChange={(event) => setFilters({ ...filters, status: event.target.value, page: 1 })}>
              <option value="">{t("all")}</option>
              {Object.entries(deliveryStates).map(([value, key]) => (
                <option key={value} value={value}>{t(key)}</option>
              ))}
            </select>
          </label>
          {(rule || status) && <Button variant="ghost" size="sm"
            onClick={() => setFilters({ rule: "", status: "", page: 1 })}>{t("clearFilters")}</Button>}
        </div>
        <p className="text-xs leading-5 text-kumo-subtle">{t("notificationDeliveriesHint")} {timeZone}</p>
      </div>
      {!valid && <TableState tone="error">{t("deliveryRuleInvalid")}</TableState>}
      {deliveries.isLoading && <TableState tone="loading">{t("loading")}</TableState>}
      {deliveries.isError && <TableState tone="error">{t("deliveryLoadFailed")}</TableState>}
      {deliveries.isSuccess && (
        <>
          {total === 0 ? <TableState tone="empty">{t(rule || status ? "noMatchingRecords" : "notificationDeliveriesEmpty")}</TableState> : (
            <TableScrollRegion label={t("notificationDeliveries")} className="resource-table directory-table">
              <Table className="w-full [&_th]:whitespace-normal [&_td]:whitespace-normal [&_td]:align-top">
                <Table.Header><Table.Row>
                  {["notificationRule", "event", "status", "deliveryTimeline", "deliveryNext"].map((key) =>
                    <Table.Head key={key}>{t(key)}</Table.Head>)}
                </Table.Row></Table.Header>
                <Table.Body>
                  {deliveries.data.list.map((row) => (
                    <Table.Row key={row.id}>
                      <Table.Cell data-label={t("notificationRule")}>
                        <div className="max-w-48 [overflow-wrap:anywhere]">
                          <p className="font-medium">{row.rule ? row.name || `#${row.rule}` : t("notificationDraftTest")}</p>
                          <p className="mt-1 text-xs text-kumo-subtle">
                            {row.name && !!row.rule && `#${row.rule} · `}{row.channel ? t(row.channel) : "—"}
                          </p>
                        </div>
                      </Table.Cell>
                      <Table.Cell data-label={t("event")}>
                        <div className="min-w-0">
                          <p>{row.event ? t(row.event) : "—"} · #{row.id}</p>
                          {row.eventId && <p className="mt-1 max-w-48 break-all font-mono text-xs text-kumo-subtle">{row.eventId}</p>}
                        </div>
                      </Table.Cell>
                      <Table.Cell data-label={t("status")}>
                        <div className="grid justify-items-start gap-1 text-xs">
                          <Badge className="whitespace-normal" variant={row.status === "auditSuccess" ? "success" : row.status === "auditFailed" ? "error" : "secondary"}>
                            {row.status ? t(row.status) : "—"}
                          </Badge>
                          <span>{t("attempt")} · {row.attempt ?? "—"}</span>
                          {row.http && <span>HTTP {row.http}</span>}
                        </div>
                      </Table.Cell>
                      <Table.Cell data-label={t("deliveryTimeline")}>
                        <div className="grid gap-1 text-xs leading-5 tabular-nums">
                          <p>{t("createdAt")} · {formatDateTime(row.created, timeZone) || "—"}</p>
                          {row.completed
                            ? <p>{t("deliveryCompleted")} · {formatUnixSeconds(row.completed, timeZone)}</p>
                            : row.updated && row.updated !== row.created && <p>{t("updatedAt")} · {formatDateTime(row.updated, timeZone)}</p>}
                        </div>
                      </Table.Cell>
                      <Table.Cell data-label={t("deliveryNext")}>
                        <div className="grid max-w-72 gap-1 text-xs leading-5 [overflow-wrap:anywhere]">
                          {row.error && <p className="text-kumo-danger">{t(row.error)}</p>}
                          {row.next && <p>{t(row.next)}</p>}
                          {row.retryAt && <p>{t("deliveryScheduled")} · {formatUnixSeconds(row.retryAt, timeZone)}</p>}
                          {!row.next && !row.error && <p>{row.status ? t("deliveryCheckLater") : "—"}</p>}
                        </div>
                      </Table.Cell>
                    </Table.Row>
                  ))}
                </Table.Body>
              </Table>
            </TableScrollRegion>
          )}
          <div className="border-t border-kumo-line px-4 py-3">
            <Pager total={deliveries.data.total} page={page} setPage={(page) => setFilters({ ...filters, page })} />
          </div>
        </>
      )}
    </section>
  );
}
