import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import { AccountBreakdown, AttentionQueue, ManagementShortcuts, type ManagementTotals } from "./ManagementHub";

const i18n = vi.hoisted(() => ({ language: "zh-CN" }));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n }),
}));

const users = { users: 12, admins: 3 };
afterEach(() => { i18n.language = "zh-CN"; });

function renderTasks(totals: ManagementTotals, auditDay?: string) {
  return renderToStaticMarkup(<MemoryRouter><AttentionQueue totals={totals} auditDay={auditDay} /></MemoryRouter>);
}

it("links each independent total to its queue and uses the server audit day", () => {
  const html = renderTasks({ ...users, pending_admissions: 2, today_alerts: 4, unassigned_devices: 0 }, "2026-11-05");
  expect(html).toContain('href="/device-admission?status=pending"');
  expect(html).toContain('href="/audit_alarm?from=2026-11-05&amp;to=2026-11-05"');
  expect(html).toContain('href="/peers?owner_id=0"');
  expect(html).toContain('data-tone="amber">2</strong>');
  expect(html).toContain('data-tone="rose">4</strong>');
  expect(html).toContain('class="ops-count">0</strong>');
});

it("does not imply that legacy servers have no pending tasks", () => {
  expect(renderTasks(users)).toBe("");
  const html = renderTasks({ ...users, pending_admissions: -1, today_alerts: 9, unassigned_devices: 1.3 });
  expect(html).toContain('href="/audit_alarm"');
  expect(html).not.toContain("/device-admission");
  expect(html).not.toContain("owner_id=");
});

it("shows full admins as a subset of users and rejects inconsistent counts", () => {
  const summary = (totals: ManagementTotals) =>
    renderToStaticMarkup(<MemoryRouter><AccountBreakdown totals={totals} /></MemoryRouter>);
  const html = summary(users);
  expect(html).toContain("width:25%");
  expect(html).toContain("完整管理员</dt><dd>3</dd>");
  expect(html).toContain("其他账号</dt><dd>9</dd>");
  expect(html).toContain('href="/groups"');
  expect(summary({ users: 0, admins: 0 })).not.toMatch(/NaN|Infinity|width:/);
  expect(summary({ users: 1, admins: 2 })).toBe("");
});

it.each([["zh-CN", "常用管理"], ["en-US", "Quick actions"], ["ru", "Быстрые действия"]])(
  "exposes the six management shortcuts in %s", (language, label) => {
    i18n.language = language;
    const html = renderToStaticMarkup(<MemoryRouter><ManagementShortcuts /></MemoryRouter>);
    expect(html).toContain(`aria-label="${label}"`);
    for (const path of ["users", "admin-roles", "device_groups", "device-admission", "strategies", "console-audit"]) {
      expect(html).toContain(`href="/${path}"`);
    }
  },
);
