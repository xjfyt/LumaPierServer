import { useId, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "@cloudflare/kumo/components/button";
import { Dialog } from "@cloudflare/kumo/components/dialog";
import { Input } from "@cloudflare/kumo/components/input";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { EnvelopeSimple } from "@phosphor-icons/react";
import { Link } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { apiPost } from "../lib/api";
import { DialogBody, DialogFooter, DialogHeader, dialogPanelClass } from "./DialogLayout";
import { GroupSelect } from "./GroupSelect";

export function InviteUser({ onFind }: { onFind?: (name: string) => void }) {
  const { t } = useTranslation();
  const toast = useKumoToastManager();
  const cache = useQueryClient();
  const formId = useId();
  const [open, setOpen] = useState(false);
  const [groupName, setGroupName] = useState("");
  const invite = useMutation({
    mutationFn: async (form: FormData) => {
      const text = (field: string) => String(form.get(field) ?? "").trim();
      const name = text("name");
      const email = text("email");
      if (!name || !email) throw new Error(t("inviteRequired"));
      const result = await apiPost<{ delivered: boolean }>("/api/admin/user/invite", {
        name, email, group_name: groupName || undefined, note: text("note") || undefined,
      });
      if (!result?.delivered) throw new Error(t("inviteUnconfirmed"));
    },
    onSuccess: () => {
      toast.add({ title: t("inviteSent"), variant: "success" });
      setOpen(false);
    },
    // Account creation can succeed even if SMTP delivery fails.
    onSettled: () => {
      void cache.invalidateQueries({ queryKey: ["users"] });
      void cache.invalidateQueries({ queryKey: ["overview"] });
    },
  });
  const submittedName = String(invite.variables?.get("name") ?? "").trim();

  return (
    <Dialog.Root open={open} onOpenChange={(next) => { if (!invite.isPending) setOpen(next); }}>
      <Button variant="secondary" icon={<EnvelopeSimple aria-hidden />}
        onClick={() => { invite.reset(); setGroupName(""); setOpen(true); }}>
        {t("inviteUser")}
      </Button>
      {open && (
        <Dialog className={dialogPanelClass}>
          <DialogHeader title={t("inviteUser")} description={t("inviteHowTo")} />
          <DialogBody>
            <form id={formId} className="grid min-w-0 gap-4 text-sm" onSubmit={(event) => {
              event.preventDefault();
              if (!invite.isPending) invite.mutate(new FormData(event.currentTarget));
            }}>
              <Link to="/settings?tab=email" className="w-fit text-kumo-link hover:underline">{t("inviteSmtp")}</Link>
              <Input name="name" label={t("username")} required autoFocus autoComplete="off" className="w-full" />
              <Input name="email" type="email" label={t("email")} required autoComplete="off" className="w-full" />
              <GroupSelect value={groupName} onChange={setGroupName} />
              <Input name="note" label={t("note")} className="w-full" />
              {invite.error && (
                <div className="space-y-1 text-xs leading-5 text-kumo-subtle">
                  <p>{t("inviteRetry")}</p>
                  {onFind && submittedName ? (
                    <button type="button" className="text-left text-sm text-kumo-link hover:underline [overflow-wrap:anywhere]"
                      onClick={() => { setOpen(false); onFind(submittedName); }}>
                      {t("inviteFind")} · {submittedName}
                    </button>
                  ) : (
                    <Link className="text-sm text-kumo-link hover:underline" to="/users">{t("users")}</Link>
                  )}
                </div>
              )}
            </form>
          </DialogBody>
          <DialogFooter error={invite.error?.message}>
            <Button variant="secondary" disabled={invite.isPending} onClick={() => setOpen(false)}>{t("cancel")}</Button>
            <Button type="submit" form={formId} variant="primary" loading={invite.isPending}>{t("inviteSend")}</Button>
          </DialogFooter>
        </Dialog>
      )}
    </Dialog.Root>
  );
}
