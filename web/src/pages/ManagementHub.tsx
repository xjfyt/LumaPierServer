import { Link } from "react-router-dom";
import { useTranslation } from "react-i18next";
import {
  ArrowRight, BellRinging, CaretRight, Desktop, FileText, Fingerprint,
  IdentificationCard, SlidersHorizontal, UserCircleGear, UserList, UsersThree,
} from "@phosphor-icons/react";

export interface ManagementTotals {
  users: number;
  admins: number;
  pending_admissions?: number;
  today_alerts?: number;
  unassigned_devices?: number;
}

const copy = {
  "zh": {
    tasks: "需要关注", admission: "待审批设备", alarms: "今日安全告警", unassigned: "未分配设备",
    accounts: "账号分布", admins: "完整管理员", members: "其他账号",
    shortcuts: "常用管理", deviceAccess: "设备准入", membersLink: "用户管理",
    policies: "管理策略", permission: "管理角色", audit: "操作审计", deviceGroups: "设备分组",
  },
  "en": {
    tasks: "Needs attention", admission: "Pending devices", alarms: "Security alerts today", unassigned: "Unassigned devices",
    accounts: "Accounts", admins: "Full admins", members: "Other accounts",
    shortcuts: "Quick actions", deviceAccess: "Device admission", membersLink: "Users",
    policies: "Policies", permission: "Admin roles", audit: "Console audit", deviceGroups: "Device groups",
  },
  "ru": {
    tasks: "Требует внимания", admission: "Ожидают допуска", alarms: "Оповещения за сегодня", unassigned: "Без владельца",
    accounts: "Учётные записи", admins: "Полные администраторы", members: "Другие записи",
    shortcuts: "Быстрые действия", deviceAccess: "Допуск устройств", membersLink: "Пользователи",
    policies: "Политики", permission: "Роли администраторов", audit: "Аудит консоли", deviceGroups: "Группы устройств",
  },
};

function useCopy() {
  const { i18n } = useTranslation();
  const lang = (i18n.resolvedLanguage || i18n.language).toLowerCase().split("-")[0];
  return lang === "ru" || lang === "zh" ? copy[lang] : copy.en;
}

export function ManagementShortcuts() {
  const text = useCopy();
  const links = [
    ["/users", text.membersLink, UserList],
    ["/admin-roles", text.permission, IdentificationCard],
    ["/device_groups", text.deviceGroups, Desktop],
    ["/device-admission", text.deviceAccess, Fingerprint],
    ["/strategies", text.policies, SlidersHorizontal],
    ["/console-audit", text.audit, FileText],
  ] as const;
  return (
    <nav aria-label={text.shortcuts} className="admin-surface ops-shortcuts">
      {links.map(([path, label, Icon]) => (
        <Link key={path} to={path}>
          <Icon size={19} className="shrink-0 text-kumo-brand" aria-hidden />
          {label}
        </Link>
      ))}
    </nav>
  );
}

function validCount(value?: number): value is number {
  return value != null && Number.isSafeInteger(value) && value >= 0;
}

export function AttentionQueue({ totals, auditDay }: { totals: ManagementTotals; auditDay?: string }) {
  const { t, i18n } = useTranslation();
  const text = useCopy();
  const format = new Intl.NumberFormat(i18n.language);
  // Include only metrics supported by the connected server. Missing counts
  // cannot be interpreted as zero, and the three populations can overlap.
  const tasks = [
    [text.admission, totals.pending_admissions, "/device-admission?status=pending", Fingerprint, "amber"],
    [text.alarms, totals.today_alerts, auditDay
      ? `/audit_alarm?from=${auditDay}&to=${auditDay}` : "/audit_alarm", BellRinging, "rose"],
    [text.unassigned, totals.unassigned_devices, "/peers?owner_id=0", UserCircleGear, "blue"],
  ] as const;
  if (!tasks.some(([, count]) => validCount(count))) return null;
  return (
    <section className="admin-surface min-w-0 border border-kumo-line p-4 sm:p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-semibold">{text.tasks}</h2>
        <Link to="/diagnostics" className="ops-link">{t("diagnostics")}<ArrowRight size={14} aria-hidden /></Link>
      </div>
      <ul className="mt-2 divide-y divide-kumo-line text-sm">
        {tasks.map(([label, count, path, Icon, tone]) => validCount(count) && (
          <li key={path}>
            <Link to={path} className="fleet-jump min-h-14">
              <span className="ops-icon" data-color={tone}><Icon size={19} aria-hidden /></span>
              <span className="flex-1">{label}</span>
              <strong className="ops-count" data-tone={count > 0 ? tone : undefined}>{format.format(count)}</strong>
              <CaretRight size={14} aria-hidden />
            </Link>
          </li>
        ))}
      </ul>
    </section>
  );
}

export function AccountBreakdown({ totals }: { totals: ManagementTotals }) {
  const { i18n, t } = useTranslation();
  const text = useCopy();
  const format = new Intl.NumberFormat(i18n.language);
  const { users, admins } = totals;
  if (!validCount(users) || !validCount(admins) || users < admins) return null;
  // This is a full-admin flag, independent of delegated and restricted roles.
  const share = users > 0 ? admins / users : 0;
  return (
    <section className="admin-surface min-w-0 border border-kumo-line p-4 sm:p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-semibold">{text.accounts}</h2>
        <Link to="/groups" className="ops-link"><UsersThree size={16} aria-hidden />{t("groups")}</Link>
      </div>
      <div className="ops-distribution" aria-hidden>
        {users > 0 && <span style={{ width: `${share * 100}%` }} />}
      </div>
      <dl className="grid gap-2 text-sm tabular-nums">
        <div><dt>{text.admins}</dt><dd>{format.format(admins)}</dd></div>
        <div><dt>{text.members}</dt><dd>{format.format(users - admins)}</dd></div>
      </dl>
    </section>
  );
}
