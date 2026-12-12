import { useMutation, useQuery } from "@tanstack/react-query";
import { Button } from "@cloudflare/kumo/components/button";
import { ArrowClockwise, DownloadSimple } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import { apiGet, http } from "../lib/api";
import { getAuthSessionId } from "../lib/auth";
import { bundleName, bundleReady, profileText, verifyBundle, type ClientBundleStatus } from "../lib/clientBundle";

const path = "/api/admin/client-bundle";

function saveFile(body: Blob, filename: string) {
  const anchor = document.createElement("a");
  anchor.href = URL.createObjectURL(body);
  anchor.download = filename;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  URL.revokeObjectURL(anchor.href);
}

export function ClientBundleDownloads() {
  const { t } = useTranslation();
  const status = useQuery({
    queryKey: ["client-bundle", getAuthSessionId()],
    queryFn: ({ signal }) => apiGet<ClientBundleStatus>(path + "/status", undefined, signal),
    retry: false,
    gcTime: 0,
  });
  const current = status.isError ? undefined : status.data;
  const profile = profileText(current?.profile);
  const ready = bundleReady(current);
  const download = useMutation({
    mutationFn: async () => {
      if (!ready) throw new Error(t("bundleUnavailable"));
      const result = await http.get<never, { bytes: ArrayBuffer; checksum: string }>(path + "/windows-x64", {
        responseType: "arraybuffer",
        transformResponse: (bytes: ArrayBuffer, headers) => {
          const mime = String(headers["content-type"] ?? "").split(";")[0];
          if (mime === "application/json") return JSON.parse(new TextDecoder().decode(bytes));
          if (mime !== "application/zip") throw new Error(t("bundleInvalid"));
          return { bytes, checksum: String(headers["x-checksum-sha256"] ?? "") };
        },
      });
      const verification = await verifyBundle(result.bytes, result.checksum);
      if (verification === "invalid") throw new Error(t("bundleInvalid"));
      saveFile(new Blob([result.bytes], { type: "application/zip" }), bundleName);
      return { checksum: result.checksum, verification };
    },
  });
  const message = current?.reason ? {
    missing: "bundleMissing",
    busy: "bundleBusy",
    invalid: "bundleInvalid",
    unconfigured: "clientSetupRequired",
  }[current.reason] : "bundleUnavailable";

  return (
    <div className="mt-3 space-y-2 border-t border-kumo-line pt-4 text-xs leading-5 text-kumo-subtle">
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" variant="primary" disabled={!ready || status.isFetching}
          loading={download.isPending} onClick={() => download.mutate()}>
          <DownloadSimple size={16} aria-hidden />Windows x64 · ZIP
        </Button>
        <Button size="sm" variant="secondary" disabled={!profile || status.isFetching}
          onClick={() => saveFile(new Blob([profile], { type: "application/json" }), "local.json")}>
          <DownloadSimple size={16} aria-hidden />{t("bundleJson")}
        </Button>
        <Button size="sm" variant="ghost" title={t("refresh")} aria-label={t("refresh")}
          disabled={status.isFetching || download.isPending} onClick={() => { download.reset(); void status.refetch(); }}>
          <ArrowClockwise size={16} aria-hidden />
        </Button>
        <span role="status">{status.isFetching ? t("loading") : ready ? t("bundleHint") : t(message)}</span>
      </div>
      {ready && current && (
        <p className="break-all">{t("bundleSource")} · {(Number(current.source_size_bytes) / 1048576).toFixed(1)} MiB · SHA-256 <code>{current.source_sha256}</code></p>
      )}
      {download.data && (
        <p className="break-all" role="status">
          {t(download.data.verification === "verified" ? "bundleVerified" : "bundleManual")} · SHA-256 <code>{download.data.checksum}</code>
        </p>
      )}
      {download.error && <p role="alert" className="text-kumo-danger">{download.error.message}</p>}
    </div>
  );
}
