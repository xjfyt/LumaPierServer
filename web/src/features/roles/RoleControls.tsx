import { useState } from "react";
import { Button } from "@cloudflare/kumo/components/button";
import { Input } from "@cloudflare/kumo/components/input";
import { CaretLeft, CaretRight, MagnifyingGlass } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";

export const pageSize = 10;

export function RoleSearch({ label, onSearch }: { label: string; onSearch: (term: string) => void }) {
  const { t } = useTranslation();
  const [input, setInput] = useState("");
  return (
    <form className="flex min-w-0 flex-wrap gap-2" onSubmit={(event) => {
      event.preventDefault();
      onSearch(input.trim());
    }}>
      <Input className="min-w-0 flex-1" type="search" value={input} aria-label={label} placeholder={label}
        onChange={(event) => {
          setInput(event.target.value);
          if (!event.target.value) onSearch("");
        }} />
      <Button type="submit" variant="secondary">
        <MagnifyingGlass size={16} aria-hidden />{t("search")}
      </Button>
    </form>
  );
}

export function RolePager({ page, total, setPage }: { page: number; total: number; setPage: (page: number) => void }) {
  const { t } = useTranslation();
  const pages = Math.max(1, Math.ceil(total / pageSize));
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 text-sm tabular-nums">
      <span role="status" className="text-kumo-subtle">{t("recordTotal", { count: total })}</span>
      {(pages > 1 || page > 1) && (
        <div className="flex items-center gap-2">
          <Button size="sm" variant="secondary" aria-label={t("consolePreviousPage")}
            disabled={page <= 1} onClick={() => setPage(page - 1)}>
            <CaretLeft size={16} aria-hidden />
          </Button>
          <span aria-live="polite">{page} / {pages}</span>
          <Button size="sm" variant="secondary" aria-label={t("consoleNextPage")}
            disabled={page >= pages} onClick={() => setPage(page + 1)}>
            <CaretRight size={16} aria-hidden />
          </Button>
        </div>
      )}
    </div>
  );
}

export function roleError(error: Error | null, t: (key: string) => string) {
  if (!error) return undefined;
  if (error.message === "Role name already exists") return t("roleDuplicate");
  if (["Remove the existing role assignment first", "Remove the existing Console role first"].includes(error.message)) {
    return t("roleExisting");
  }
  return error.message || t("operationFailed");
}
