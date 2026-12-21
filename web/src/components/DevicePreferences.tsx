import { Button } from "@cloudflare/kumo/components/button";
import { Dialog } from "@cloudflare/kumo/components/dialog";
import { Input } from "@cloudflare/kumo/components/input";
import { Star } from "@phosphor-icons/react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { isAxiosError } from "axios";
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { getAuthSessionId } from "../lib/auth";
import { confirmImport, ownedPreference, previewImport, savePreference, type DevicePreference } from "../lib/devicePreferences";
import { compactDialogPanelClass, DialogBody, DialogFooter, DialogHeader } from "./DialogLayout";

export function DevicePreferenceButton({ row }: { row: Record<string, unknown> }) {
  const value = ownedPreference(row);
  return value && <Editor key={value.id} value={value} />;
}

function Editor({ value }: { value: DevicePreference }) {
  const { t } = useTranslation();
  const cache = useQueryClient();
  const formId = useId();
  // Snapshot the version at open. Background heartbeat polls must not advance it under a draft.
  const [draft, setDraft] = useState<{ base: DevicePreference; session: string } | null>(null);
  const save = useMutation({
    mutationFn: async (data: FormData) => {
      if (!draft?.session || draft.session !== getAuthSessionId()) throw new Error("Session changed");
      await savePreference(draft.base, String(data.get("alias") ?? ""), data.has("favorite"));
    },
    onSuccess: () => setDraft(null),
    onSettled: () => { void cache.invalidateQueries({ queryKey: ["my_peer"] }); },
  });
  const conflict = isAxiosError(save.error) && [404, 409].includes(save.error.response?.status ?? 0);
  const title = t("personalDevice") + " · " + value.id;
  return (
    <Dialog.Root open={!!draft} onOpenChange={(open) => {
      if (save.isPending) return;
      save.reset();
      setDraft(open ? { base: value, session: getAuthSessionId() } : null);
    }}>
      <Dialog.Trigger render={<Button type="button" size="sm" variant="ghost" className="min-h-9 max-sm:min-h-11"
        title={title} aria-label={value.favorite ? title + " · " + t("favoriteDevice") : title} />}>
        <Star aria-hidden size={18} weight={value.favorite ? "fill" : "regular"}
          className={value.favorite ? "text-kumo-warning" : "text-kumo-subtle"} />
      </Dialog.Trigger>
      {draft && <Dialog size="sm" className={compactDialogPanelClass}>
        <DialogHeader title={title} description={t("personalDeviceHint")} />
        <DialogBody>
          <form id={formId} className="grid gap-3 text-sm" onSubmit={(event) => {
            event.preventDefault();
            if (!save.isPending && !conflict) save.mutate(new FormData(event.currentTarget));
          }}>
            <Input label={t("alias")} name="alias" autoComplete="off" maxLength={128}
              defaultValue={draft.base.alias} disabled={save.isPending} className="w-full" />
            <label className="flex min-h-10 items-center gap-2">
              <input type="checkbox" className="size-4" name="favorite" disabled={save.isPending}
                defaultChecked={draft.base.favorite} />
              {t("favoriteDevice")}
            </label>
          </form>
        </DialogBody>
        <DialogFooter error={save.error && t(conflict ? "preferenceConflict" : "operationFailed")}>
          <Dialog.Close render={<Button variant="secondary" disabled={save.isPending} />}>{t("cancel")}</Dialog.Close>
          <Button variant="primary" type="submit" form={formId} disabled={conflict || save.isPending}
            loading={save.isPending}>{t("save")}</Button>
        </DialogFooter>
      </Dialog>}
    </Dialog.Root>
  );
}

export function PreferenceImportButton() {
  const { t } = useTranslation();
  const cache = useQueryClient();
  const [session, setSession] = useState("");
  const preview = useMutation({ mutationFn: previewImport });
  const apply = useMutation({
    mutationFn: async () => {
      if (!session || session !== getAuthSessionId() || !preview.data?.eligible) throw new Error("Invalid preview");
      return confirmImport();
    },
    onSettled: () => { void cache.invalidateQueries({ queryKey: ["my_peer"] }); },
  });
  const result = apply.data ?? preview.data;
  const failed = preview.isError || apply.isError;
  function start() {
    apply.reset();
    setSession(getAuthSessionId());
    preview.mutate();
  }
  return (
    <Dialog.Root open={!!session} onOpenChange={(open) => {
      if (apply.isPending) return;
      if (open) start();
      else setSession("");
    }}>
      <Dialog.Trigger render={<Button type="button" variant="secondary" />}>{t("preferenceImport")}</Dialog.Trigger>
      {session && <Dialog size="sm" className={compactDialogPanelClass}>
        <DialogHeader title={t("preferenceImport")} description={t("preferenceImportHint")} />
        <DialogBody>
          <div role="status" className="grid gap-2 text-sm tabular-nums">
            {preview.isPending && t("loading")}
            {result && !failed && <>
              <p>{t("preferenceTotals", { total: result.total })}</p>
              <p>{t("preferenceMerged", { merged: result.merged })}</p>
              <p>{t("preferenceSkipped", { skipped: result.skipped })}</p>
              <p className="font-medium">{result.preview
                ? t("preferenceEligible", { eligible: result.eligible })
                : t("preferenceImported", { inserted: result.inserted })}</p>
            </>}
          </div>
        </DialogBody>
        <DialogFooter error={failed && t("operationFailed")}>
          <Dialog.Close render={<Button variant="secondary" disabled={apply.isPending} />}>{t("close")}</Dialog.Close>
          {failed && <Button variant="primary" onClick={start}>{t("preferencePreviewAgain")}</Button>}
          {!failed && result?.preview && result.eligible > 0 && <Button variant="primary"
            disabled={apply.isPending} loading={apply.isPending} onClick={() => apply.mutate()}>
            {t("preferenceConfirm")}
          </Button>}
        </DialogFooter>
      </Dialog>}
    </Dialog.Root>
  );
}
