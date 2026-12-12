import { useTranslation } from "react-i18next";
import { Checkbox } from "@cloudflare/kumo/components/checkbox";
import { Switch } from "@cloudflare/kumo/components/switch";
import { controlOptions, restrictionLabels, type ControlMode, type ControlRestrictions } from "./controlPolicy";

export function ControlFields({ value, mode, personal, inherited, disabled, onChange }: {
  value: ControlRestrictions;
  mode: ControlMode;
  personal?: boolean;
  inherited?: ControlRestrictions;
  disabled: boolean;
  onChange: (value: ControlRestrictions) => void;
}) {
  const { t } = useTranslation();
  const groups = mode === "extended"
    ? ["controlInteraction", "controlMedia", "controlSystem"]
    : [personal ? "controlPersonal" : "roleRestrictions"];
  return (
    <div className="grid min-w-0 gap-3 text-sm [overflow-wrap:anywhere]">
      <div className="space-y-1.5">
        {mode === "extended" && <h3 className="font-medium">{t(personal ? "controlPersonal" : "roleRestrictions")}</h3>}
        <p className="text-xs leading-5 text-kumo-subtle">{t(personal ? "controlPersonalHint" : "roleControlOptions")}</p>
        <p className="text-xs leading-5 text-kumo-subtle">{t(mode === "extended" ? "controlCompatibility" : "controlLegacy")}</p>
      </div>
      <div className={mode === "extended" ? "grid min-w-0 gap-3 md:grid-cols-3" : ""}>
        {groups.map((group) => (
          <fieldset key={group} className="grid min-w-0 content-start gap-3 rounded-lg border border-kumo-line p-3">
            <legend className="max-w-full px-1 font-medium">{t(group)}</legend>
            {controlOptions.map(([key, label, section]) => {
              if (value[key] === undefined || (mode === "extended" && group !== section)) return null;
              const checked = value[key];
              const update = (next: boolean) => onChange({ ...value, [key]: next });
              return personal ? (
                <div key={key} className="grid min-w-0 gap-1">
                  <Switch label={t(label)} checked={checked} disabled={disabled} onCheckedChange={update} />
                  {inherited?.[key] && <span className="text-xs text-kumo-subtle">{t("controlInherited")}</span>}
                </div>
              ) : (
                <Checkbox key={key} label={t(label)} checked={checked} disabled={disabled}
                  onCheckedChange={(next) => update(!!next)} />
              );
            })}
          </fieldset>
        ))}
      </div>
    </div>
  );
}

export function ControlReview({ value, before, enabled, count }: {
  value: ControlRestrictions;
  before: ControlRestrictions;
  enabled: boolean;
  count?: number;
}) {
  const { t } = useTranslation();
  const added = controlOptions.filter(([key]) => !before[key] && value[key]);
  const removed = controlOptions.filter(([key]) => before[key] && !value[key]);
  return (
    <div className="grid min-w-0 gap-3 leading-5">
      <div className="space-y-2 rounded-lg border border-kumo-line p-3">
        <h3 className="font-semibold">{t("roleAfterSave")} · {t(enabled ? "enabled" : "disabled")}</h3>
        <p>{restrictionLabels(value, t)}</p>
      </div>
      {added.length > 0 && <p><strong>{t("controlAdded")}</strong> · {added.map(([, label]) => t(label)).join(" · ")}</p>}
      {removed.length > 0 && (
        <p className="text-kumo-danger">
          <strong>{t("controlRemoved")}</strong> · {removed.map(([, label]) => t(label)).join(" · ")}
        </p>
      )}
      {count !== undefined && <p>{t("roleAffected", { count })}</p>}
      {!enabled && <p>{t("controlInactive")}</p>}
      <p className="text-xs leading-5 text-kumo-subtle">{t("controlRolesHint")}</p>
    </div>
  );
}
