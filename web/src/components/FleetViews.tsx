import { useEffect, useState } from "react";
import { Button } from "@cloudflare/kumo/components/button";
import { Dialog } from "@cloudflare/kumo/components/dialog";
import { Input } from "@cloudflare/kumo/components/input";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { BookmarkSimple, Cards, CheckCircle, Rows, SquaresFour, Star, Trash } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import {
  FLEET_NAME_LIMIT, FLEET_VIEW_LIMIT, parseFleetViews, validFleetFilters,
  type FleetMode, type FleetView,
} from "../lib/fleetViews";
import type { FilterDef } from "../resource/types";
import { ConfirmDialog } from "./ConfirmDialog";
import { DialogBody, DialogFooter, DialogHeader, dialogPanelClass } from "./DialogLayout";
import "./FleetViews.css";

const modes = {
  cards: { label: "deviceCards", icon: Cards },
  table: { label: "deviceTable", icon: Rows },
  wall: { label: "deviceWall", icon: SquaresFour },
  watch: { label: "deviceWatchWall", icon: Star },
};

function readViews(key: string) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function FleetViews({ storageKey, mode, filters, fields, managed, apply }: {
  storageKey: string;
  managed: boolean;
  mode: FleetMode;
  filters: FleetView["filters"];
  fields: FilterDef[];
  apply: (view: FleetView) => void;
}) {
  const { t } = useTranslation();
  const toast = useKumoToastManager();
  const [raw, setRaw] = useState(() => readViews(storageKey));
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [removing, setRemoving] = useState("");
  const [error, setError] = useState("");
  const views = parseFleetViews(raw, fields, managed);
  const active = (view: FleetView) => view.mode === mode &&
    Object.keys(view.filters).length === Object.keys(filters).length &&
    Object.entries(view.filters).every(([key, value]) => filters[key] === value);
  const nameTaken = views.some((view) => view.name === name.trim());
  const current = views.find(active);
  const atLimit = views.length >= FLEET_VIEW_LIMIT;
  const invalid = !validFleetFilters(filters, fields);

  useEffect(() => {
    const sync = (event: StorageEvent) => {
      if (event.key !== storageKey && event.key !== null) return;
      setRaw(readViews(storageKey));
      setRemoving("");
      setError("");
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, [storageKey]);

  const persist = (next: FleetView[]) => {
    try {
      const latest = localStorage.getItem(storageKey);
      if (raw !== latest) {
        setRaw(latest);
        setRemoving("");
        setError("fleetViewsChanged");
        return false;
      }
      const encoded = next.length ? JSON.stringify(next) : null;
      if (encoded) localStorage.setItem(storageKey, encoded);
      else localStorage.removeItem(storageKey);
      setRaw(encoded);
      setError("");
      return true;
    } catch {
      setError("fleetViewStorageError");
      return false;
    }
  };
  const summary = (display: FleetMode, values: FleetView["filters"]) => [
    t(modes[display].label),
    ...fields.filter(({ name }) => values[name]).map((field) => {
      const value = values[field.name];
      const option = field.options?.find((entry) => String(entry.value) === value);
      if (option && !option.literal) return t(option.label);
      const label = field.name === "id" && values.exact_id ? "fleetExactId" : field.label;
      return `${t(label)} ${option?.label || value}`;
    }),
  ].join(" · ");
  const problem = invalid ? "fleetViewInvalid" : atLimit ? "fleetViewLimit" : nameTaken ? "fleetViewDuplicate" : "";

  return (
    <Dialog.Root open={open} onOpenChange={(next) => {
      setOpen(next);
      setName("");
      setRemoving("");
      setError("");
    }}>
      <Dialog.Trigger render={<Button variant="secondary" title={current?.name || t("fleetViews")} />}>
        <BookmarkSimple size={16} weight={current ? "fill" : "regular"} aria-hidden className={managed ? undefined : "max-[360px]:hidden"} />
        <span className="fleet-views-label">{t("fleetViews")}</span>
        {views.length > 0 && <span className="text-xs tabular-nums text-kumo-subtle">{views.length}</span>}
      </Dialog.Trigger>
      <Dialog className={dialogPanelClass}>
        <DialogHeader title={t("fleetViews")} />
        <DialogBody>
          <Dialog.Description className="mb-4 text-sm leading-6 text-kumo-subtle">{t("fleetViewScope")}</Dialog.Description>
          <form className="grid gap-3" onSubmit={(event) => {
            event.preventDefault();
            if (!name.trim() || name.length > FLEET_NAME_LIMIT || problem) return;
            if (persist([{ name: name.trim(), mode, filters }, ...views])) {
              setOpen(false);
              toast.add({ title: t("fleetViewSaved", { name: name.trim() }), variant: "success" });
            }
          }}>
            <div className="flex flex-wrap items-end gap-2">
              <div className="min-w-0 flex-1 basis-36">
                <Input label={t("fleetViewName")} value={name} maxLength={FLEET_NAME_LIMIT}
                  className="w-full min-w-0" onChange={(event) => setName(event.target.value)} />
              </div>
              <Button type="submit" disabled={!name.trim() || Boolean(problem)}>{t("save")}</Button>
            </div>
            <p className="text-xs leading-5 text-kumo-subtle [overflow-wrap:anywhere]">{summary(mode, filters)}</p>
            {problem && <p role="status" className="text-sm text-kumo-warning">
              {t(problem, { limit: FLEET_VIEW_LIMIT })}
            </p>}
          </form>
          {views.length > 0 && (
            <ul className="mt-4 divide-y divide-kumo-line border-t border-kumo-line">
              {views.map((view) => {
                const Icon = modes[view.mode].icon;
                const details = summary(view.mode, view.filters);
                return (
                  <li key={view.name} className="flex items-center gap-1 py-1">
                    <button type="button" aria-label={t("fleetViewApply", { name: view.name })}
                      aria-current={current === view || undefined} aria-description={details}
                      className="flex min-w-0 flex-1 items-center gap-3 rounded-lg px-2 py-2.5 text-left text-sm hover:bg-kumo-tint"
                      onClick={() => { apply(view); setOpen(false); }}>
                      <Icon aria-hidden size={18} className="shrink-0 text-kumo-brand" />
                      <span className="min-w-0 flex-1">
                        <span className="block font-medium [overflow-wrap:anywhere]">{view.name}</span>
                        <span className="mt-0.5 block truncate text-xs text-kumo-subtle" title={details}>{details}</span>
                      </span>
                      {current === view && <CheckCircle aria-hidden weight="fill" size={18} className="shrink-0 text-kumo-brand" />}
                    </button>
                    <Button variant="ghost" aria-label={t("fleetViewDelete", { name: view.name })}
                      onClick={() => { setError(""); setRemoving(view.name); }}>
                      <Trash aria-hidden size={16} />
                    </Button>
                  </li>
                );
              })}
            </ul>
          )}
        </DialogBody>
        <DialogFooter error={!removing && error ? t(error) : undefined}>
          <Button variant="secondary" onClick={() => setOpen(false)}>{t("close")}</Button>
        </DialogFooter>
        {removing && (
          <ConfirmDialog open title={t("fleetViewDeleteTitle")}
            description={t("fleetViewDeleteHint", { name: removing })} cancelLabel={t("cancel")} confirmLabel={t("delete")}
            error={error ? t(error) : undefined}
            onOpenChange={() => { setRemoving(""); setError(""); }}
            onConfirm={() => { if (persist(views.filter((view) => view.name !== removing))) setRemoving(""); }} />
        )}
      </Dialog>
    </Dialog.Root>
  );
}
