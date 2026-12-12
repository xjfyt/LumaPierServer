import { renderToStaticMarkup } from "react-dom/server";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { expect, it, vi } from "vitest";
import { backupStatusKey } from "../lib/storageProfiles";
import { RemoteBackupPanel } from "./RemoteBackupPanel";

vi.mock("../lib/api", () => ({ apiGet: vi.fn(), apiPost: vi.fn() }));
vi.mock("@cloudflare/kumo/components/toast", () => ({ useKumoToastManager: () => ({ add: vi.fn() }) }));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: "en" } }),
}));

function show(fields: Record<string, unknown>) {
  const client = new QueryClient();
  client.setQueryData(backupStatusKey, { sqlite: false, targets: [], ...fields });
  return renderToStaticMarkup(
    <QueryClientProvider client={client}><RemoteBackupPanel timeZone="Asia/Shanghai" /></QueryClientProvider>,
  );
}

it("shows the deployment summary in the configured time zone without SQLite actions or old archive data", () => {
  const view = show({
    database: "postgresql",
    deployment_backup: { status: "verified", finished_at: "2026-12-12T23:12:34Z", bytes: 1234567 },
    last_run: { archive: "previous-snapshot", targets: [] },
  });
  expect(view).toContain("deploymentBackup_verified");
  expect(view).toContain("2026-12-13 07:12:34");
  expect(view).toContain("1,234,567");
  expect(view).toContain("bash backup.sh");
  expect(view).not.toMatch(/remoteBackupRun|previous-snapshot|backupStorageTargets/);
});

it("distinguishes absent, unreadable and unconfigured deployment summaries", () => {
  for (const status of ["unconfigured", "missing", "unreadable"]) {
    const view = show({ database: "postgresql", deployment_backup: { status } });
    expect(view).toContain(`deploymentBackup_${status}`);
    expect(view).not.toContain("deploymentBackupSize");
  }
  expect(show({ database: "postgresql", deployment_backup: { status: "verified", bytes: 30 } }))
    .toContain("deploymentBackup_unreadable");
});

it("keeps the original SQLite workflow and avoids inferring PostgreSQL on older or MySQL servers", () => {
  expect(show({ sqlite: true })).toContain("remoteBackupRun");
  for (const view of [show({}), show({ database: "mysql" })]) {
    expect(view).toContain("remoteBackupSqliteOnly");
    expect(view).not.toMatch(/deploymentBackupTitle|remoteBackupRun|bash backup.sh/);
  }
});
