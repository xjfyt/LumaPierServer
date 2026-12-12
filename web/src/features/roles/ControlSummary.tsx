import { useTranslation } from "react-i18next";
import { effectiveControls, restrictionLabels, type ControlPolicy, type ControlRestrictions } from "./controlPolicy";

export function ControlSummary({ policy, draft }: { policy: ControlPolicy; draft?: ControlRestrictions }) {
  const { t } = useTranslation();
  const { role, effective } = policy;
  return (
    <dl className="space-y-2 rounded-lg border border-kumo-line bg-kumo-recessed p-3 text-sm leading-5 [overflow-wrap:anywhere]">
      <div>
        <dt className="text-xs text-kumo-subtle">{t("controlAssignment")}</dt>
        <dd>{role ? `${role.name} · ${t(role.enabled ? "enabled" : "disabled")}` : t("controlNotAssigned")}</dd>
        {role?.enabled && <dd className="text-xs text-kumo-subtle">{restrictionLabels(role.info, t)}</dd>}
      </div>
      <div>
        <dt className="text-xs text-kumo-subtle">{t("controlEffective")}</dt>
        <dd className="font-medium">{restrictionLabels(effective, t)}</dd>
      </div>
      {draft && (
        <div aria-live="polite">
          <dt className="text-xs text-kumo-subtle">{t("controlExpected")}</dt>
          <dd className="font-medium text-kumo-brand">
            {restrictionLabels(effectiveControls(draft, role), t)}
          </dd>
        </div>
      )}
    </dl>
  );
}
