import { Button } from "@cloudflare/kumo/components/button";
import { Link } from "@cloudflare/kumo/components/link";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { CopySimple } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import { Link as RouterLink, useOutletContext } from "react-router-dom";
import { auditDevice } from "../lib/auditDevice";
import { copyToClipboard } from "../lib/clipboard";

export function DeviceAuditId({
  id: value,
  device,
  fallbackTarget,
}: {
  id: unknown;
  device?: unknown;
  fallbackTarget?: "device";
}) {
  const { t } = useTranslation();
  const canViewDevices = useOutletContext<boolean>() === true;
  const toasts = useKumoToastManager();
  const id = typeof value === "string" ? value : "";
  if (!id.trim()) return "—";

  const { canLink, primary, note } = auditDevice(id, device, canViewDevices, fallbackTarget);
  const copyLabel = `${t("copy")} ${t("deviceId")} ${id}`;
  const idClass = "block max-w-40 truncate font-mono text-sm tabular-nums";
  const primaryClass = primary === id ? idClass : "block max-w-40 truncate text-sm font-medium";
  const copy = async () => {
    if (await copyToClipboard(id)) {
      toasts.add({ title: t("copied"), variant: "success" });
    } else {
      toasts.add({ title: t("operationFailed"), variant: "error" });
    }
  };

  return (
    <span className="audit-device-id inline-flex items-center gap-1">
      <span className="min-w-0">
        {canLink ? (
          <Link
            render={
              <RouterLink to={{
                pathname: "/peers",
                search: new URLSearchParams({ id }).toString(),
              }} />
            }
            className={primaryClass}
            title={[primary, note, t("openDeviceInList")]
              .filter((text, index, items) => text && items.indexOf(text) === index)
              .join("\n")}
          >
            {primary}
          </Link>
        ) : <span className={primaryClass} title={primary}>{primary}</span>}
        {primary !== id && (
          <span className={`${idClass} text-kumo-subtle`} title={id}>{id}</span>
        )}
      </span>
      <Button
        type="button"
        size="sm"
        shape="square"
        variant="ghost"
        className="audit-device-copy size-9 shrink-0 text-kumo-subtle hover:text-kumo-default max-sm:size-11"
        aria-label={copyLabel}
        title={copyLabel}
        onClick={() => void copy()}
        icon={<CopySimple size={16} aria-hidden />}
      />
    </span>
  );
}
