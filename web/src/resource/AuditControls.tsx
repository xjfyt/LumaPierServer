import { useId, useRef, useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { Button } from "@cloudflare/kumo/components/button";
import { Input } from "@cloudflare/kumo/components/input";
import { Select } from "@cloudflare/kumo/components/select";
import { CaretDown, DownloadSimple, Funnel } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import { InlineMessage } from "../components/InlineMessage";
import { GroupSelect } from "../components/GroupSelect";
import { apiGet, http } from "../lib/api";
import { auditPageIds, isSelectedCsv } from "./auditExport";
import { auditRange } from "./auditRange";
import type { FilterDef } from "./types";
import { fleetLabels } from "./fleetLabels";

export function AuditExport({
  api,
  filename,
  params,
  total,
  rows,
  idField,
  page,
  refresh,
  disabled,
}: {
  api: string;
  filename: string;
  params: Record<string, string>;
  total: number;
  rows: Record<string, unknown>[];
  idField: string;
  page: number;
  refresh: () => void;
  disabled: boolean;
}) {
  const { t } = useTranslation();
  const ids = auditPageIds(rows, idField);
  const download = useMutation({
    mutationFn: async (scope: "all" | "page") => {
      if (scope === "page" && !ids) throw new Error(t("auditInvalidPage"));
      const csv = scope === "page"
        ? await http.get<never, string>(`${api}/export`, {
          params: { ...params, ids },
          responseType: "text",
          transformResponse: (body: string, headers) => {
            const mime = headers["content-type"];
            if (String(mime).startsWith("application/json")) return JSON.parse(body);
            // Older servers may ignore ids and send every matching record.
            if (!isSelectedCsv(mime, headers["x-audit-export-scope"])) throw new Error(t("auditScopeUnavailable"));
            return body;
          },
        })
        : await apiGet<string>(`${api}/export`, params);
      if (typeof csv !== "string") throw new Error(t("operationFailed"));
      // The browser can strip the BOM when decoding the API response as text.
      const utf8 = csv.startsWith("\uFEFF") ? csv : `\uFEFF${csv}`;
      const data = new Blob([utf8], { type: "text/csv;charset=utf-8" });
      const link = document.createElement("a");
      link.href = URL.createObjectURL(data);
      link.download = scope === "page" ? filename.replace(/\.csv$/, `-page-${page}.csv`) : filename;
      document.body.appendChild(link);
      link.click();
      link.remove();
      URL.revokeObjectURL(link.href);
    },
  });

  return (
    <div className="mb-4 flex flex-wrap items-center gap-2">
      <Button
        type="button"
        variant="secondary"
        className="min-h-11 sm:min-h-0"
        icon={<DownloadSimple aria-hidden />}
        loading={download.isPending && download.variables === "all"}
        disabled={download.isPending || disabled || total > 1000}
        onClick={() => download.mutate("all")}
        aria-describedby="audit-export-limit"
      >
        {t("auditExportCsv")}
      </Button>
      <Button type="button" variant="secondary" className="min-h-11 sm:min-h-0" icon={<DownloadSimple aria-hidden />}
        loading={download.isPending && download.variables === "page"}
        disabled={download.isPending || disabled || !ids} onClick={() => download.mutate("page")}
        aria-describedby="audit-export-limit">
        {t("auditExportPage", { count: rows.length })}
      </Button>
      <p id="audit-export-limit" className={`text-sm ${total > 1000 ? "text-kumo-warning" : "text-kumo-subtle"}`}>
        {total > 1000 ? t("auditTooLarge", { count: total }) : t("auditExportLimitHint")}
      </p>
      {(download.error || (rows.length > 0 && !ids)) && (
        <div className="flex w-full flex-wrap items-center gap-2">
          <InlineMessage tone="error">{download.error
            ? download.error.message || t("operationFailed")
            : t("auditInvalidPage")}</InlineMessage>
          <Button size="sm" variant="secondary" disabled={disabled}
            onClick={() => { download.reset(); refresh(); }}>{t("refresh")}</Button>
        </div>
      )}
    </div>
  );
}

export function ResourceFilters({
  definitions,
  filters,
  setFilter,
  clearFilters,
  timeZone,
  setAuditRange,
  showDeviceGroups,
}: {
  definitions: FilterDef[];
  filters: Record<string, string>;
  setFilter: (name: string, value: string) => void;
  clearFilters: () => void;
  timeZone?: string;
  setAuditRange: (range: { from: string; to: string }) => void;
  showDeviceGroups: boolean;
}) {
  const { t, i18n } = useTranslation();
  const panel = useRef<HTMLDivElement>(null);
  const fleet = definitions.some((field) => field.name === "inspection");
  const filterId = useId();
  const activeCount = definitions.filter((field) => filters[field.name]).length;
  const [mobileOpen, setMobileOpen] = useState(activeCount > 0);
  const advanced = definitions.filter((field) => field.advanced);
  const selectedCount = advanced.filter((field) => filters[field.name]).length;
  const [expanded, setExpanded] = useState(selectedCount > 0);
  const reset = Object.values(filters).some(Boolean) && (
    <Button size="sm" variant="ghost" onClick={() => {
      clearFilters();
      panel.current?.querySelector<HTMLElement>('input:not([type="hidden"]), [role="combobox"]')?.focus();
    }}>{t("clearFilters")}</Button>
  );
  return (
    <div ref={panel} className={`admin-filter-panel mb-4 rounded-xl border border-kumo-line p-4 ${fleet ? "max-sm:py-1.5" : ""}`}>
      {fleet && (
        <button type="button" className="flex min-h-11 w-full items-center gap-2 text-left text-sm font-medium sm:hidden"
          aria-expanded={mobileOpen} aria-controls={filterId} onClick={() => setMobileOpen(!mobileOpen)}>
          <Funnel size={17} aria-hidden />{t("fleetFilterPanel")}
          {activeCount > 0 && <span className="rounded-md bg-kumo-tint px-2 text-xs text-kumo-link">{activeCount}</span>}
          <CaretDown size={15} aria-hidden className={`ml-auto ${mobileOpen ? "rotate-180" : ""}`} />
        </button>
      )}
      <div id={filterId} className={timeZone
        ? "grid items-end gap-3 [grid-template-columns:repeat(auto-fit,minmax(min(100%,9.5rem),1fr))]"
        : `flex flex-wrap items-end gap-3 ${fleet ? mobileOpen ? "max-sm:pb-2" : "max-sm:hidden" : ""}`}>
        {definitions.map((filter) => {
          if (filter.advanced && !expanded) return null;
          const isWide = filter.name === "q" || filter.name === "path";
          const options = filter.type === "select"
            ? [
              { value: "all", label: t(filter.allLabel ?? "all") },
              ...(filter.options ?? []).map(({ label, value, literal }) => ({
                value: String(value), label: literal ? label : t(label),
              })),
            ]
            : [];
          return (
            <div key={filter.name} data-fleet-filter={fleet ? filter.name : undefined}
              className={isWide ? "min-w-0 basis-full sm:basis-60" : "min-w-0 basis-[calc(50%-0.375rem)] sm:basis-44"}>
              {filter.type === "user_group" || (filter.type === "device_group" && showDeviceGroups) ? (
                <GroupSelect filter device={filter.type === "device_group"} value={filters[filter.name] ?? ""}
                  onChange={(value) => setFilter(filter.name, value)} />
              ) : filter.type === "select" ? (
                <Select<string>
                  label={t(filter.label)}
                  value={filters[filter.name] || "all"}
                  items={options}
                  onValueChange={(value) => setFilter(filter.name, value === "all" ? "" : value ?? "")}
                  className="min-h-11 min-w-0 w-full sm:min-h-0"
                >
                  {options.map(({ label, value }) => (
                    <Select.Option key={value} value={value}>{label}</Select.Option>
                  ))}
                </Select>
              ) : (
                <Input
                  label={filter.name === "owner_id" ? fleetLabels(i18n.language).ownerId
                    : fleet && filter.name === "username" ? fleetLabels(i18n.language).localUser
                    : t(filter.name === "id" && filters.exact_id ? "fleetExactId" : filter.label)}
                  type={filter.type === "date" ? "date" : filter.type === "device_group" ? "number" : "text"}
                  inputMode={filter.name === "token_id" || filter.name === "owner_id" ? "numeric" : undefined}
                  min={filter.type === "device_group" ? 0 : undefined}
                  className="min-h-11 min-w-0 w-full sm:min-h-0"
                  placeholder={filter.name === "q" ? t("auditKeywordPlaceholder") : undefined}
                  value={filters[filter.name] ?? ""}
                  onChange={(event) => setFilter(filter.name, event.target.value)}
                />
              )}
            </div>
          );
        })}
        {advanced.length > 0 && (
          <Button variant="secondary" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
            {t(expanded ? "deviceLessFilters" : "deviceMoreFilters")}{selectedCount ? ` (${selectedCount})` : ""}
          </Button>
        )}
        {!timeZone && reset}
      </div>
      {timeZone && (
        <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2">
          <div role="group" aria-label={t("deviceActivityPeriod")} className="flex flex-wrap gap-2">
            {([1, 7, 30] as const).map((days) => {
              const range = auditRange(days, timeZone);
              const active = range.from === filters.from && range.to === filters.to;
              return (
                <Button key={days} size="sm" variant={active ? "primary" : "secondary"} aria-pressed={active}
                  onClick={() => setAuditRange(auditRange(days, timeZone))}>
                  {days === 1 ? t("auditToday") : t("deviceActivityDays", { count: days })}
                </Button>
              );
            })}
          </div>
          <p className="text-xs leading-5 text-kumo-subtle">{t("auditDateTimezone", { timeZone })}</p>
          {reset}
        </div>
      )}
    </div>
  );
}
