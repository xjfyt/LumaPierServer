import { useTranslation } from "react-i18next";
import { controlOptions, type ControlPolicy, type ControlRestrictions } from "./model";

export function ControlSummary({ policy, draft }: { policy: ControlPolicy; draft?: ControlRestrictions }) {
  const { t } = useTranslation();
  const { role, effective } = policy;
  const labels = (values: ControlRestrictions) =>
    controlOptions.filter(([key]) => values[key]).map(([, label]) => t(label)).join(" · ") || t("roleNoRestrictions");
  return (
    <dl className="space-y-2 rounded-lg border border-kumo-line bg-kumo-recessed p-3 text-sm leading-5 [overflow-wrap:anywhere]">
      <div>
        <dt className="text-xs text-kumo-subtle">{t("controlAssignment")}</dt>
        <dd>{role ? `${role.name} · ${t(role.enabled ? "enabled" : "disabled")}` : t("controlNotAssigned")}</dd>
        {role?.enabled && <dd className="text-xs text-kumo-subtle">{labels(role.info)}</dd>}
      </div>
      <div>
        <dt className="text-xs text-kumo-subtle">{t("controlEffective")}</dt>
        <dd className="font-medium">{labels(effective)}</dd>
      </div>
      {draft && (
        <div aria-live="polite">
          <dt className="text-xs text-kumo-subtle">{t("controlExpected")}</dt>
          <dd className="font-medium text-kumo-brand">
            {controlOptions.filter(([key]) => draft[key] || (role?.enabled && role.info[key]))
              .map(([, label]) => t(label)).join(" · ") || t("roleNoRestrictions")}
          </dd>
        </div>
      )}
    </dl>
  );
}
