import { useId } from "react";
import { useInfiniteQuery } from "@tanstack/react-query";
import { Button } from "@cloudflare/kumo/components/button";
import { useTranslation } from "react-i18next";
import { apiGet } from "../lib/api";
import { getAuthSessionId } from "../lib/auth";

const pageSize = 100;
interface GroupPage {
  list: { id: number; name: string }[];
  total: number;
}

export function GroupSelect({ device = false, filter = false, destination = false, value, onChange }: {
  device?: boolean;
  filter?: boolean;
  destination?: boolean;
  value: string;
  onChange: (value: string, label?: string) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const path = device ? "/api/admin/device_group/list" : "/api/admin/group/list";
  const groups = useInfiniteQuery({
    queryKey: ["group-select", getAuthSessionId(), path],
    initialPageParam: 1,
    queryFn: ({ pageParam, signal }) => apiGet<GroupPage>(path, { page: pageParam, page_size: pageSize }, signal),
    getNextPageParam: (last, pages) =>
      last.list.length && pages.reduce((count, item) => count + item.list.length, 0) < last.total ? pages.length + 1 : undefined,
  });

  const options = groups.data?.pages.flatMap((page) => page.list) ?? [];
  const byId = filter || destination;
  const missing = byId && value && value !== "0" && !options.some((group) => String(group.id) === value);
  const defaultName = !byId && options.find((group) => group.id === 1)?.name;
  return (
    <div className="min-w-0">
      <label htmlFor={id} className="mb-1.5 block text-sm font-medium">{t(device ? "targetDeviceGroup" : "ruleUserGroup")}</label>
      <select id={id} value={value} onChange={({ target }) => destination
        ? onChange(target.value, target.selectedOptions[0]?.label)
        : onChange(target.value)}
        className="min-h-9 w-full min-w-0 rounded-lg border border-kumo-line bg-kumo-base px-2 text-sm">
        <option value="">{t(destination ? "moveChoose" : filter ? "all" : "inviteDefaultGroup")}{defaultName ? ` · ${defaultName}` : ""}</option>
        {byId && <option value="0">{t("groupUnassigned")}</option>}
        {missing && <option value={value}>#{value}</option>}
        {options.map((group) => (
          <option key={group.id} value={byId ? String(group.id) : group.name}>
            {destination ? `${group.name} · #${group.id}` : group.name}
          </option>
        ))}
      </select>
      {groups.error && <p className="mt-1 text-sm text-kumo-danger" role="alert">{groups.error.message}</p>}
      {(groups.hasNextPage || groups.error) && (
        <Button type="button" size="sm" variant="ghost" disabled={groups.isFetching}
          onClick={() => groups.hasNextPage ? void groups.fetchNextPage() : void groups.refetch()}>
          {t(groups.error ? "retryLoad" : "groupMore")}
        </Button>
      )}
    </div>
  );
}
