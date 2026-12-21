import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@cloudflare/kumo/components/button";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { Star } from "@phosphor-icons/react";
import { deviceWatchKey, isDeviceRowId, parseDeviceWatch, WATCH_LIMIT } from "../lib/deviceWatch";
import { ConfirmDialog } from "./ConfirmDialog";

export function useDeviceWatch(account?: string) {
  const key = deviceWatchKey(account);
  const { t } = useTranslation();
  const toast = useKumoToastManager();
  const [ids, setIds] = useState(() => {
    try { return parseDeviceWatch(key && localStorage.getItem(key)); }
    catch { return []; }
  });
  const [confirm, setConfirm] = useState(false);

  useEffect(() => {
    if (!key) return;
    const sync = (event: StorageEvent) => {
      if (event.key === key || event.key === null) setIds(parseDeviceWatch(event.newValue));
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, [key]);

  if (!key) return null;
  const save = (next: number[]) => {
    try {
      if (next.length) localStorage.setItem(key, JSON.stringify(next));
      else localStorage.removeItem(key);
      setIds(next);
    } catch {
      toast.add({ title: t("deviceWatchSaveFailed"), variant: "error" });
    }
  };
  return {
    ids,
    button(row: Record<string, unknown>) {
      const id = row.row_id;
      if (!isDeviceRowId(id)) return null;
      const watched = ids.includes(id);
      const label = t(watched ? "deviceUnwatch" : "deviceWatch");
      return (
        <Button type="button" variant="ghost" size="sm" className="min-h-11 shrink-0 sm:min-h-9"
          aria-label={`${label} · ${row.id}`} aria-pressed={watched} title={label}
          onClick={() => {
            if (watched) save(ids.filter((value) => value !== id));
            else if (ids.length < WATCH_LIMIT) save([...ids, id]);
            else toast.add({ title: t("deviceWatchLimit", { limit: WATCH_LIMIT }), variant: "error" });
          }}>
          <Star aria-hidden size={17} weight={watched ? "fill" : "regular"} className={watched ? "text-kumo-brand" : ""} />
        </Button>
      );
    },
    controls: (
      <div className="mb-3 flex flex-wrap items-center gap-2 text-sm text-kumo-subtle">
        <p role="status" className="mr-auto">{t("deviceWatchHint", { count: ids.length, limit: WATCH_LIMIT })}</p>
        {ids.length > 0 && (
          <Button variant="ghost" size="sm" onClick={() => setConfirm(true)}>{t("clearDeviceWatch")}</Button>
        )}
        {confirm && (
          <ConfirmDialog open title={t("clearDeviceWatch")} description={t("clearDeviceWatchHint")}
            cancelLabel={t("cancel")} confirmLabel={t("clear")} onOpenChange={setConfirm}
            onConfirm={() => { save([]); setConfirm(false); }} />
        )}
      </div>
    ),
  };
}
