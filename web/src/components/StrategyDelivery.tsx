import { Badge } from "@cloudflare/kumo/components/badge";
import { useTranslation } from "react-i18next";
import { formatDateTime } from "../lib/dateFormat";

export interface StrategyDeliveryStatus {
  state: "unknown" | "waiting" | "offered" | "reported";
  changed_at: string | null;
}

export function StrategyDelivery({ delivery, timeZone }: {
  delivery?: StrategyDeliveryStatus | null;
  timeZone?: string;
}) {
  const { t } = useTranslation();
  const state = delivery?.state;
  const label = state === "reported" ? "strategyReported" : state === "offered" ? "strategyOffered"
    : state === "waiting" ? "strategyWaiting" : "strategyDeliveryUnknown";
  const changed = (state === "offered" || state === "reported") && delivery?.changed_at;
  return (
    <div className="grid min-w-0 gap-2 text-sm" role="status">
      <div className="flex flex-wrap items-center gap-2">
        <Badge className="max-w-full whitespace-normal" variant={state === "reported" ? "info" : "secondary"}>{t(label)}</Badge>
        {changed && (
          <span className="text-xs text-kumo-subtle">
            {t("strategyDeliveryChanged")} · {formatDateTime(changed, timeZone)} {timeZone}
          </span>
        )}
      </div>
      {state === "reported" && <p className="text-xs leading-5 text-kumo-subtle">{t("strategyReportedHint")}</p>}
    </div>
  );
}
