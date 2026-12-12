import { Badge } from "@cloudflare/kumo/components/badge";
import { Button } from "@cloudflare/kumo/components/button";
import { useTranslation } from "react-i18next";
import { formatDateTime } from "../lib/dateFormat";

export type DeploymentBackup =
  | { status: "unconfigured" | "missing" | "unreadable" }
  | { status: "verified"; finished_at: string; bytes: number };

export type BackupFailure =
  | { status: "unreadable" }
  | { status: "failed"; failed_at: string; stage: "stop" | "export" | "archive" | "restart" | "checksum" | "report" | "cleanup" };

function displayZone(zone?: string) {
  try {
    return new Intl.DateTimeFormat("en", { timeZone: zone }).resolvedOptions().timeZone;
  } catch {
    return new Intl.DateTimeFormat().resolvedOptions().timeZone;
  }
}

export function DeploymentBackupPanel({ summary, failure, timeZone, refreshing, refresh }: {
  summary?: DeploymentBackup | null;
  failure?: BackupFailure;
  timeZone?: string;
  refreshing: boolean;
  refresh: () => void;
}) {
  const { t, i18n } = useTranslation();
  const zone = displayZone(timeZone);
  const verified = summary?.status === "verified" && typeof summary.finished_at === "string" &&
    Number.isFinite(Date.parse(summary.finished_at)) && Number.isSafeInteger(summary.bytes) && summary.bytes > 0
    ? summary : null;
  const state = verified ? "verified" : !summary || summary.status === "unconfigured" ? "unconfigured"
    : summary.status === "missing" ? "missing" : "unreadable";

  return (
    <section id="remote-backup" className="grid min-w-0 gap-5 rounded-lg border border-kumo-line bg-kumo-elevated p-4 sm:p-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 className="text-lg font-semibold">{t("deploymentBackupTitle")}</h2>
        <Button type="button" variant="secondary" className="max-sm:min-h-11" disabled={refreshing} onClick={refresh}>
          {t("refresh")}
        </Button>
      </div>
      {failure && (
        <div role="alert" className="grid gap-1 rounded-lg border border-kumo-danger p-3 text-sm text-kumo-danger">
          <strong>{t(failure.status === "failed" ? "backupAttemptFailed" : "backupFailureUnreadable")}</strong>
          {failure.status === "failed" && (
            <p>{t(`backupStage_${failure.stage}`)} · {formatDateTime(failure.failed_at, zone)} {zone}</p>
          )}
          <p>{t("backupCheckService")}</p>
        </div>
      )}
      <div className="min-w-0 space-y-3" role="status">
        <Badge variant={verified && !failure ? "success" : state === "unreadable" ? "error" : "secondary"}>
          {t(verified && failure ? "backupLastVerified" : `deploymentBackup_${state}`)}
        </Badge>
        {verified && (
          <dl className="grid gap-4 rounded-lg border border-kumo-line bg-kumo-base p-4 sm:grid-cols-2">
            <div>
              <dt className="text-sm text-kumo-subtle">{t("deploymentBackupFinished")}</dt>
              <dd className="mt-1 font-medium tabular-nums">
                <time dateTime={verified.finished_at}>{formatDateTime(verified.finished_at, zone)}</time>
                <span className="ml-2 text-xs text-kumo-subtle [overflow-wrap:anywhere]">{zone}</span>
              </dd>
            </div>
            <div>
              <dt className="text-sm text-kumo-subtle">{t("deploymentBackupSize")}</dt>
              <dd className="mt-1 font-medium tabular-nums [overflow-wrap:anywhere]">
                {new Intl.NumberFormat(i18n.language, { style: "unit", unit: "byte" }).format(verified.bytes)}
              </dd>
            </div>
          </dl>
        )}
        <p className="max-w-3xl text-sm leading-6 text-kumo-subtle">{t(`deploymentBackupHint_${state}`)}</p>
      </div>
      <div className="min-w-0 space-y-2 border-t border-kumo-line pt-4 text-sm leading-6">
        <h3 className="font-semibold">{t("deploymentBackupHost")}</h3>
        <p className="max-w-3xl text-kumo-subtle">{t("deploymentBackupInstructions")}</p>
        <code className="block select-all rounded-lg border border-kumo-line bg-kumo-base px-3 py-2">bash backup.sh</code>
        <p className="max-w-3xl text-kumo-subtle">
          {t("deploymentBackupRecovery")} <code className="[overflow-wrap:anywhere]">docs/05-maintenance/01-recovery.md</code>
        </p>
      </div>
    </section>
  );
}
