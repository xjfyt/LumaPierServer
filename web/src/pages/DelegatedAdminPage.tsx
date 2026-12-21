import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Badge } from "@cloudflare/kumo/components/badge";
import { Button } from "@cloudflare/kumo/components/button";
import { Checkbox } from "@cloudflare/kumo/components/checkbox";
import { Select } from "@cloudflare/kumo/components/select";
import { Table } from "@cloudflare/kumo/components/table";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { InlineMessage } from "../components/InlineMessage";
import { TableState } from "../components/TableState";
import { apiGet, apiPut } from "../lib/api";
import { getAuthSessionId } from "../lib/auth";

interface Resource { id: number; name: string }
interface Scopes { groups: Resource[] }
interface Page<T> { list: T[]; total: number }
interface User { id: number; username: string; nickname: string; status: number }

const endpoint = "/api/admin/delegated";
const pageSize = 20;
const surface = "min-w-0 rounded-lg border border-kumo-line bg-kumo-elevated";

function delegatedKey() {
  return ["delegated", getAuthSessionId()];
}

export function DelegatedAdminPage() {
  const { t } = useTranslation();
  const scopes = useQuery({
    queryKey: [...delegatedKey(), "scopes"],
    queryFn: () => apiGet<Scopes>(`${endpoint}/scopes`),
  });

  return (
    <div className="space-y-6">
      <h1 className="text-2xl font-semibold">{t("delegationTitle")}</h1>
      {scopes.isPending && <TableState tone="loading">{t("loading")}</TableState>}
      {scopes.isError && <InlineMessage tone="error">{scopes.error.message}</InlineMessage>}
      {scopes.isSuccess && <DelegatedResources scopes={scopes.data} />}
    </div>
  );
}

function DelegatedResources({ scopes: { groups } }: { scopes: Scopes }) {
  const { t } = useTranslation();
  const [groupId, setGroupId] = useState<number | undefined>(() => groups[0]?.id);
  const group = groups.find(({ id }) => id === groupId) ?? groups[0];

  if (!group) return <TableState tone="empty">{t("delegationEmpty")}</TableState>;

  return (
    <section className="space-y-3" aria-labelledby="delegated-groups">
      <h2 id="delegated-groups" className="text-lg font-semibold">{t("delegationUserGroups")}</h2>
      <p className="text-sm text-kumo-subtle">{t("delegationUsersHint")}</p>
      <ResourceSelect label={t("delegationUserGroup")} resources={groups} value={group.id} onChange={setGroupId} />
      <GroupUsers key={group.id} groupId={group.id} />
    </section>
  );
}

function ResourceSelect({ label, resources, value, onChange }: {
  label: string;
  resources: Resource[];
  value: number;
  onChange: (value: number) => void;
}) {
  return (
    <div className="max-w-sm">
      <Select<number>
        label={label}
        value={value}
        items={resources.map(({ id, name }) => ({ value: id, label: name }))}
        onValueChange={(id) => { if (id !== null) onChange(id); }}
      >
        {resources.map(({ id, name }) => <Select.Option key={id} value={id}>{name}</Select.Option>)}
      </Select>
    </div>
  );
}

function Pager({ page, total, change }: { page: number; total: number; change: (page: number) => void }) {
  const { t } = useTranslation();
  const last = Math.max(1, Math.ceil(total / pageSize));
  if (page === 1 && last === 1) return null;
  return (
    <div className="flex flex-wrap items-center justify-end gap-2 border-t border-kumo-line px-4 py-3 text-sm">
      <span className="text-kumo-subtle">{page} / {last}</span>
      <Button size="sm" variant="secondary" disabled={page <= 1} onClick={() => change(page - 1)}>{t("consolePreviousPage")}</Button>
      <Button size="sm" variant="secondary" disabled={page >= last} onClick={() => change(page + 1)}>{t("consoleNextPage")}</Button>
    </div>
  );
}

function GroupUsers({ groupId }: { groupId: number }) {
  const { t } = useTranslation();
  const client = useQueryClient();
  const toast = useKumoToastManager();
  const key = delegatedKey();
  const path = `${endpoint}/groups/${groupId}/users`;
  const [page, setPage] = useState(1);
  const [selected, setSelected] = useState<number[]>([]);
  const [confirmDisable, setConfirmDisable] = useState(false);
  const users = useQuery({
    queryKey: [...key, path, page],
    queryFn: () => apiGet<Page<User>>(path, { page, page_size: pageSize }),
  });
  const selection = users.data?.list.filter((user) => selected.includes(user.id)) ?? [];
  const update = useMutation({
    mutationFn: (enabled: boolean) => apiPut(`${path}/status`, { enabled, user_ids: selection.map(({ id }) => id) }),
    onSuccess: async () => {
      setSelected([]);
      setConfirmDisable(false);
      await client.invalidateQueries({ queryKey: [...key, path] });
      toast.add({ title: t("operationSuccess"), variant: "success" });
    },
  });

  return (
    <div className={surface}>
      <div className="flex flex-wrap gap-2 border-b border-kumo-line px-4 py-3">
        <Button size="sm" variant="secondary"
          disabled={users.isError || update.isPending || !selection.some(({ status }) => status !== 1)}
          onClick={() => update.mutate(true)}>{t("delegationEnableUsers")}</Button>
        <Button size="sm" variant="secondary"
          disabled={users.isError || update.isPending || !selection.some(({ status }) => status === 1)}
          onClick={() => { update.reset(); setConfirmDisable(true); }}>{t("delegationDisableUsers")}</Button>
      </div>
      {update.isError && !confirmDisable && <InlineMessage tone="error">{update.error.message}</InlineMessage>}
      {users.isSuccess && users.data.list.length > 0 && (
        <div className="overflow-x-auto">
          <Table>
            <Table.Header><Table.Row>
              <Table.Head>{t("delegationSelectUser")}</Table.Head>
              <Table.Head>{t("username")}</Table.Head>
              <Table.Head>{t("nickname")}</Table.Head>
              <Table.Head>{t("status")}</Table.Head>
            </Table.Row></Table.Header>
            <Table.Body>
              {users.data.list.map((user) => (
                <Table.Row key={user.id}>
                  <Table.Cell><Checkbox
                    aria-label={t("delegationSelectAccount", { username: user.username })}
                    checked={selected.includes(user.id)}
                    disabled={update.isPending}
                    onCheckedChange={(checked) => setSelected((ids) => checked ? [...ids, user.id] : ids.filter((id) => id !== user.id))}
                  /></Table.Cell>
                  <Table.Cell>{user.username}</Table.Cell>
                  <Table.Cell>{user.nickname || "—"}</Table.Cell>
                  <Table.Cell><Badge>{t(user.status === 1 ? "enabled" : "disabled")}</Badge></Table.Cell>
                </Table.Row>
              ))}
            </Table.Body>
          </Table>
        </div>
      )}
      {users.isPending && <TableState tone="loading">{t("loading")}</TableState>}
      {users.isError && <TableState tone="error">{users.error.message}</TableState>}
      {users.isSuccess && users.data.list.length === 0 && <TableState tone="empty">{t("noData")}</TableState>}
      <Pager page={page} total={users.data?.total ?? 0} change={(next) => { setSelected([]); setPage(next); }} />
      <ConfirmDialog open={confirmDisable}
        title={t("delegationDisableUsers")} description={t("delegationDisableConfirm")}
        confirmLabel={t("delegationDisableUsers")} cancelLabel={t("cancel")}
        error={update.error?.message} loading={update.isPending}
        onOpenChange={(open) => { if (!update.isPending) setConfirmDisable(open); }}
        onConfirm={() => update.mutate(false)}
      />
    </div>
  );
}
