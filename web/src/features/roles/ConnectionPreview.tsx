import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "@cloudflare/kumo/components/button";
import { Input } from "@cloudflare/kumo/components/input";
import { useTranslation } from "react-i18next";
import { InlineMessage } from "../../components/InlineMessage";
import { apiPost } from "../../lib/api";
import { getAuthSessionId } from "../../lib/auth";

type Request = { username: string; device_id: string };
type Decision = { allowed: boolean; reason: string };

export function ConnectionPreview({ username, deviceId }: { username?: string; deviceId?: string }) {
  const { t } = useTranslation();
  const [account, setAccount] = useState("");
  const [device, setDevice] = useState("");
  const [submitted, setSubmitted] = useState<Request>();
  const form = { username: (username ?? account).trim(), device_id: (deviceId ?? device).trim() };
  const preview = useQuery({
    queryKey: ["connection-preview", getAuthSessionId(), submitted],
    queryFn: () => apiPost<Decision>("/api/admin/connection-grants/preview", submitted),
    enabled: Boolean(submitted),
    gcTime: 0,
    retry: false,
    refetchOnWindowFocus: false,
  });

  return (
    <form className="grid min-w-0 gap-3 text-sm" onSubmit={(event) => {
      event.preventDefault();
      if (!form.username || !form.device_id || preview.isFetching) return;
      if (submitted) void preview.refetch();
      else setSubmitted(form);
    }}>
      <p className="leading-5 text-kumo-subtle">{t("connectionPreviewHint")}</p>
      <div className="grid items-end gap-3 [grid-template-columns:repeat(auto-fit,minmax(min(100%,10rem),1fr))]">
        <Input label={t("username")} value={username ?? account} readOnly={username !== undefined} maxLength={128}
          className="min-w-0 max-sm:min-h-11" autoComplete="off"
          onChange={(event) => { setAccount(event.target.value); setSubmitted(undefined); }} />
        <Input label={t("deviceId")} value={deviceId ?? device} readOnly={deviceId !== undefined} maxLength={128}
          className="min-w-0 max-sm:min-h-11" autoComplete="off"
          onChange={(event) => { setDevice(event.target.value); setSubmitted(undefined); }} />
        <Button type="submit" variant="secondary" className="max-sm:min-h-11" loading={preview.isFetching}
          disabled={!form.username || !form.device_id}>{t("connectionGrantCheck")}</Button>
      </div>
      {submitted && (
        <div role="status" className="[overflow-wrap:anywhere]">
          {preview.isFetching ? t("loading") : preview.error || !preview.data ? (
            <InlineMessage tone="error">{t("connectionGrantPreviewFailed")}</InlineMessage>
          ) : (
            <InlineMessage tone={preview.data.allowed ? "success" : "error"}>
              {t(`connectionDecision_${preview.data.reason}`, { defaultValue: t("connectionGrantPreviewFailed") })}
            </InlineMessage>
          )}
        </div>
      )}
    </form>
  );
}
