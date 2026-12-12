import { Button } from "@cloudflare/kumo/components/button";
import { Checkbox } from "@cloudflare/kumo/components/checkbox";
import { useTranslation } from "react-i18next";
import {
  accessFor, availablePermissions, permissionGroups, roleMenus, scopeNames, togglePermission,
  type AdminAccess, type Scope,
} from "./adminPermissions";
import type { NamedRole } from "./model";

export function PermissionFields({ access, editing, onChange }: {
  access: AdminAccess;
  editing: boolean;
  onChange: (value: AdminAccess) => void;
}) {
  const { t } = useTranslation();
  const allowed = availablePermissions(access.type);
  return (
    <>
      <label className="grid min-w-0 gap-1.5">
        {t("roleResourceScope")}
        <select aria-label={t("roleResourceScope")} value={access.type} disabled={editing}
          className="min-h-9 w-full rounded-lg border border-kumo-line bg-kumo-base px-2 disabled:opacity-70"
          onChange={(event) => onChange(accessFor({ type: Number(event.target.value) as Scope }))}>
          {Object.entries(scopeNames).map(([type, key]) => <option key={type} value={type}>{t(key)}</option>)}
        </select>
        <span className="text-xs leading-5 text-kumo-subtle">{t(editing ? "roleTypeLocked" : "roleTypeReset")}</span>
      </label>
      <div className="grid min-w-0 gap-3 sm:grid-cols-2">
        {Object.entries(permissionGroups).map(([label, codes]) => {
          const options = codes.filter((code) => allowed.includes(code));
          if (!options.length) return null;
          return (
            <fieldset key={label} className="grid min-w-0 content-start gap-2 rounded-lg border border-kumo-line p-3">
              <legend className="px-1 font-medium">{t(label)}</legend>
              {options.map((code) => (
                <Checkbox key={code} label={t(`rolePermission${code}`)} checked={access.permissions.includes(code)}
                  disabled={code === 513 && access.permissions.includes(517)}
                  onCheckedChange={(checked) => onChange(togglePermission(access, code, !!checked))} />
              ))}
              {label === "devices" && access.permissions.includes(517) && (
                <p className="text-xs leading-5 text-kumo-subtle">{t("roleViewRequired")}</p>
              )}
            </fieldset>
          );
        })}
      </div>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <MenuPreview access={access} />
        {editing && access.permissions.length > 0 && (
          <Button size="sm" variant="secondary-destructive" onClick={() => onChange(accessFor({ type: access.type }))}>
            {t("roleClearPermissions")}
          </Button>
        )}
      </div>
    </>
  );
}

function MenuPreview({ access }: { access: AdminAccess }) {
  const { t } = useTranslation();
  const menus = roleMenus(access).map((key) => t(key));
  return (
    <p className="min-w-0 flex-1 basis-60 text-xs leading-5 text-kumo-subtle">
      {menus.length ? t("roleConsoleMenus", { menus: menus.join(" · ") })
        : access.permissions.length ? t("roleApiOnly") : t("roleEmpty")}
    </p>
  );
}

export function PermissionSummary({ access }: { access: AdminAccess }) {
  const { t } = useTranslation();
  return (
    <div className="grid min-w-0 gap-1 whitespace-normal text-sm leading-5 [overflow-wrap:anywhere]">
      {access.permissions.length > 0 && (
        <p>{access.permissions.map((code) => t(`rolePermission${code}`, { defaultValue: String(code) })).join(" · ")}</p>
      )}
      {access.user_groups.length > 0 && <p>{t("groups")} · {access.user_groups.join(" · ")}</p>}
      {access.device_groups.length > 0 && <p>{t("deviceGroups")} · {access.device_groups.join(" · ")}</p>}
      {access.unassigned && <p>{t("roleUnassigned")}</p>}
      <MenuPreview access={access} />
    </div>
  );
}

export function PermissionReview({ access, before, count }: {
  access: AdminAccess;
  before?: NamedRole;
  count?: number;
}) {
  const { t } = useTranslation();
  const previous = accessFor(before);
  const lines = (next: AdminAccess, old: AdminAccess) => [
    ...next.permissions.filter((id) => !old.permissions.includes(id)).map((id) => t(`rolePermission${id}`)),
    ...next.user_groups.filter((name) => !old.user_groups.includes(name)).map((name) => `${t("groups")} · ${name}`),
    ...next.device_groups.filter((name) => !old.device_groups.includes(name)).map((name) => `${t("deviceGroups")} · ${name}`),
    ...(next.unassigned && !old.unassigned ? [t("roleUnassigned")] : []),
  ];
  const added = lines(access, previous);
  const removed = lines(previous, access);
  return (
    <div className="grid min-w-0 gap-3 leading-5 [overflow-wrap:anywhere]">
      <section className="space-y-2 rounded-lg border border-kumo-line p-3">
        <h3 className="font-semibold">{t("roleAfterSave")} · {t(scopeNames[access.type])}</h3>
        <PermissionSummary access={access} />
      </section>
      {before && added.length > 0 && (
        <p><strong>{t("ruleAdd", { count: added.length })}</strong> · {added.join(" · ")}</p>
      )}
      {removed.length > 0 && (
        <p className="text-kumo-danger"><strong>{t("ruleRemove", { count: removed.length })}</strong> · {removed.join(" · ")}</p>
      )}
      {before && count !== undefined && <p>{t("roleAffected", { count })}</p>}
      {!access.permissions.length && <p className="font-medium text-kumo-danger">{t("roleClearedHint")}</p>}
      <p className="text-xs leading-5 text-kumo-subtle">{t("roleMergeHint")}</p>
    </div>
  );
}
