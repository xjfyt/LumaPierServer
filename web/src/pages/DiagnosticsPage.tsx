import { useMutation } from "@tanstack/react-query";
import { Badge } from "@cloudflare/kumo/components/badge";
import { Button } from "@cloudflare/kumo/components/button";
import { Table } from "@cloudflare/kumo/components/table";
import {
  CheckCircle,
  Pulse,
  WarningCircle,
  XCircle,
} from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { cn } from "@cloudflare/kumo/utils";
import { TableState } from "../components/TableState";
import { TableScrollRegion } from "../components/TableScrollRegion";
import { usePublicAdminConfig } from "../lib/adminTitle";
import { apiPost } from "../lib/api";
import { formatDateTime } from "../lib/dateFormat";
import { diagnosticSnapshot } from "../lib/diagnosticReport";
import { StorageCapacity, capacityStatus, type Capacity } from "./StorageCapacity";

type DiagnosticStatus = "ok" | "warning" | "error";

interface DiagnosticsReport {
  generated_at: string;
  capacity?: Capacity;
  summary: {
    ok: number;
    warning: number;
    error: number;
  };
  checks: {
    key: string;
    label: string;
    status: DiagnosticStatus;
    message: string;
    elapsed_ms: number;
  }[];
}

// The API embeds technical details in the message. Only translate recognized formats.
const diagnosticFormats: Record<string, [RegExp, string][]> = {
  "database/ok": [[/^Database connection is healthy$/, "diagDatabaseOk"]],
  "database/error": [[/^Database ping failed: ([\s\S]+)$/, "diagDatabaseError"]],
  "api_runtime/ok": [[/^API runtime is available, version (.+)$/, "diagApiVersion"]],
  "api_runtime/warning": [[/^Missing runtime fields: (.+)$/, "diagApiMissing"]],
  "webclient_config/ok": [[/^WebClient defaults are complete$/, "diagWebClientOk"]],
  "webclient_config/warning": [[/^Missing values: (.+)$/, "diagWebClientMissing"]],
  "tcp/ok": [[/^(\S+:\d+) accepts TCP connections$/, "diagTcpOk"]],
  "tcp/warning": [[/^Port is not configured$/, "diagTcpMissing"]],
  "tcp/error": [
    [/^(\S+:\d+) is not reachable: ([\s\S]+)$/, "diagTcpError"],
    [/^(\S+:\d+) timed out$/, "diagTcpTimeout"],
  ],
  "ready/ok": [[/^HBB[SR] readiness returned (HTTP 200)$/, "diagReadyResponse"]],
  "ready/error": [
    [/^HBB[SR] readiness returned (HTTP \d{3})$/, "diagReadyResponse"],
    [/^(\S+:\d+) readiness check failed or timed out$/, "diagReadyTimeout"],
    [/^Invalid (HBB[SR]_HEALTH_PORT)$/, "diagReadyInvalid"],
    [/^Could not initialize readiness check$/, "diagReadyInit"],
  ],
};

export function diagnosticMessage(
  { key, status, message }: Pick<DiagnosticsReport["checks"][number], "key" | "status" | "message">,
  t: TFunction,
) {
  const group = key === "id_command_port" || key === "relay_command_port" ? "tcp"
    : key === "hbbs_readiness" || key === "hbbr_readiness" ? "ready"
    : key === "api_runtime" || key === "database" || key === "webclient_config" ? key : undefined;
  if (!group) return message;
  for (const [pattern, translation] of diagnosticFormats[`${group}/${status}`] ?? []) {
    const match = message.match(pattern);
    if (match) return t(translation, { value: match[1], detail: match[2] });
  }
  return message;
}

function downloadDiagnostics(data: DiagnosticsReport) {
  const report = JSON.stringify(diagnosticSnapshot(data), null, 2);
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([report], { type: "application/json;charset=utf-8" }));
  link.download = "lumapier-diagnostics.json";
  document.body.appendChild(link);
  try {
    link.click();
  } finally {
    link.remove();
    URL.revokeObjectURL(link.href);
  }
}

export function DiagnosticsPage() {
  const { t } = useTranslation();
  const adminConfig = usePublicAdminConfig();
  const displayTimeZone = adminConfig.data?.timezone?.trim() || undefined;
  const diagnostics = useMutation({
    mutationFn: () => apiPost<DiagnosticsReport>("/api/admin/diagnostics/run"),
  });
  const data = diagnostics.data;

  return (
    <div className="space-y-5">
      <div className="flex flex-col gap-3 lg:flex-row lg:items-end lg:justify-between">
        <div>
          <h1 className="text-2xl font-semibold">{t("diagnostics")}</h1>
          <p className="mt-1 max-w-3xl text-sm leading-6 text-kumo-subtle">
            {t("diagnosticsHint")}
          </p>
        </div>
        <Button
          variant="primary"
          onClick={() => diagnostics.mutate()}
          loading={diagnostics.isPending}
        >
          {t("runDiagnostics")}
        </Button>
      </div>

      <section className="rounded-lg border border-kumo-line bg-kumo-elevated p-5">
        <div className="mb-4 flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="flex items-start gap-3">
            <div className="flex size-9 shrink-0 items-center justify-center rounded-lg border border-kumo-line bg-kumo-base text-kumo-brand">
              <Pulse size={18} />
            </div>
            <div>
              <h2 className="text-base font-semibold">{t("runtimeChecks")}</h2>
              <p className="mt-1 text-sm text-kumo-subtle">
                {data
                  ? t("diagnosticsGenerated", {
                      value: formatDateTime(data.generated_at, displayTimeZone),
                    })
                  : t("diagnosticsEmptyHint")}
              </p>
            </div>
          </div>
          {data && (
            <div className="flex flex-wrap gap-2">
              <Badge>{t("ok")}: {data.summary.ok}</Badge>
              <Badge>{t("warning")}: {data.summary.warning}</Badge>
              <Badge>{t("error")}: {data.summary.error}</Badge>
            </div>
          )}
        </div>

        {data && diagnostics.isSuccess && (
          <div className="mb-4 flex flex-wrap items-center gap-3">
            <Button type="button" variant="secondary" aria-describedby="diagnostic-export-hint"
              onClick={() => downloadDiagnostics(data)}>
              {t("diagnosticDownload")}
            </Button>
            <p id="diagnostic-export-hint" className="min-w-0 flex-1 basis-72 text-sm leading-6 text-kumo-subtle">
              {t("diagnosticExportHint")}
            </p>
          </div>
        )}
        {!data && !diagnostics.isPending && !diagnostics.error && (
          <TableState tone="empty">{t("diagnosticsEmptyState")}</TableState>
        )}
        {diagnostics.isPending && (
          <TableState tone="loading">{t("loading")}</TableState>
        )}
        {diagnostics.error && (
          <TableState tone="error">
            {(diagnostics.error as Error).message || t("operationFailed")}
          </TableState>
        )}
        {data && (
          <TableScrollRegion label={t("runtimeChecks")} className="directory-table rounded-lg border border-kumo-line">
            <Table>
              <Table.Header>
                <Table.Row>
                  <Table.Head>{t("status")}</Table.Head>
                  <Table.Head>{t("checkItem")}</Table.Head>
                  <Table.Head>{t("message")}</Table.Head>
                  <Table.Head>{t("elapsed")}</Table.Head>
                </Table.Row>
              </Table.Header>
              <Table.Body>
                {data.checks.map((check) => (
                  <Table.Row key={check.key}>
                    <Table.Cell data-label={t("status")}>
                      <StatusPill status={check.status} />
                    </Table.Cell>
                    <Table.Cell data-label={t("checkItem")} className="font-medium">
                      {check.key === "storage_capacity" ? t("capacity")
                        : t(`diagnostic_${check.key}`, { defaultValue: check.label })}
                    </Table.Cell>
                    <Table.Cell data-label={t("message")}>
                      <span className="block max-w-3xl whitespace-normal text-sm [overflow-wrap:anywhere] lg:min-w-72">
                        {check.key === "storage_capacity" && data.capacity
                          ? t(`capacity_${capacityStatus(data.capacity)}`) : diagnosticMessage(check, t)}
                      </span>
                    </Table.Cell>
                    <Table.Cell data-label={t("elapsed")} className="font-mono text-xs tabular-nums">
                      <span className="font-sans text-kumo-subtle lg:hidden">{t("elapsed")}</span>
                      {check.elapsed_ms}ms
                    </Table.Cell>
                  </Table.Row>
                ))}
              </Table.Body>
            </Table>
          </TableScrollRegion>
        )}
      </section>
      {data?.capacity && <StorageCapacity capacity={data.capacity} />}
    </div>
  );
}

function StatusPill({ status }: { status: DiagnosticStatus }) {
  const { t } = useTranslation();
  const Icon =
    status === "ok" ? CheckCircle : status === "warning" ? WarningCircle : XCircle;
  return (
    <span
      className={cn(
        "inline-flex min-h-7 items-center justify-self-start gap-1.5 rounded-md border px-2.5 text-xs font-medium",
        status === "ok" &&
          "border-kumo-success/25 bg-kumo-success-tint/60 text-kumo-success",
        status === "warning" &&
          "border-kumo-warning/25 bg-kumo-warning-tint/60 text-kumo-warning",
        status === "error" &&
          "border-kumo-danger/25 bg-kumo-danger-tint/40 text-kumo-danger",
      )}
    >
      <Icon size={14} weight={status === "ok" ? "fill" : "regular"} />
      {t(status)}
    </span>
  );
}
