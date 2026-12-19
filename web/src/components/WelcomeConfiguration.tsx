import { useEffect, useState, type ReactNode } from "react";
import { Link } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { Button } from "@cloudflare/kumo/components/button";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { ArrowSquareOut, CopySimple, GearSix, HardDrives } from "@phosphor-icons/react";
import { createQrDataUrl } from "../lib/qrCode";
import { copyToClipboard } from "../lib/clipboard";

export interface ClientConfiguration {
  id_server: string;
  relay_server: string;
  api_server: string;
  key: string;
  encoded_config: string;
  filename_hint: string;
  mobile_config_text: string;
}

const serverFields = [
  ["id_server", "idServer"],
  ["relay_server", "relayServer"],
  ["api_server", "apiServer"],
  ["key", "publicKey"],
] as const;
const clientFields = [
  ["encoded_config", "encodedConfig"],
  ["filename_hint", "windowsFilename"],
] as const;

function MobileCode({ value }: { value: string }) {
  const { t } = useTranslation();
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    createQrDataUrl(value, { margin: 4, width: 384, errorCorrectionLevel: "M" })
      .then((data) => { if (!cancelled) setUrl(data); })
      .catch(() => { if (!cancelled) setUrl(""); });
    return () => { cancelled = true; };
  }, [value]);

  return (
    <figure className="grid justify-items-center gap-2 self-center text-center xl:border-l xl:border-kumo-line xl:pl-5">
      {url ? (
        <img width={192} height={192} src={url} alt={t("mobileConfigQrAlt")} className="rounded-md border border-kumo-line" />
      ) : (
        <span role="status" className="text-sm">{url === null ? t("loading") : t("operationFailed")}</span>
      )}
      <figcaption className="max-w-60 text-xs leading-5 text-kumo-subtle">{t("mobileImportHint")}</figcaption>
    </figure>
  );
}

export function WelcomeConfiguration({ config, error, children }: { config?: ClientConfiguration; error?: Error | null; children?: ReactNode }) {
  const { t, i18n } = useTranslation();
  const toast = useKumoToastManager();
  const ready = Boolean(config?.id_server?.trim() && config.key?.trim());
  const language = i18n.language === "zh-CN" ? "zh-cn" : "en";

  const copy = async (value: string) => {
    const success = await copyToClipboard(value);
    toast.add({ title: success ? t("copied") : t("manualCopy"), variant: success ? "success" : "error" });
  };

  return (
    <section className="admin-surface min-w-0 border border-kumo-line p-4 sm:p-5">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-kumo-line pb-4">
        <h2 className="flex items-center gap-2 font-semibold">
          <HardDrives size={20} className="text-kumo-brand" aria-hidden />
          {t("clientConnection")}
        </h2>
        <div className="flex flex-wrap gap-x-5 gap-y-2 text-sm text-kumo-link">
          <a className="inline-flex items-center gap-1.5 hover:underline"
            href={`https://rustdesk.com/docs/${language}/self-host/client-configuration/`}
            target="_blank" rel="noreferrer">
            {t("clientGuide")} <ArrowSquareOut size={16} aria-hidden />
          </a>
          <Link className="inline-flex items-center gap-1.5 hover:underline" to="/webclient-settings">
            <GearSix size={16} aria-hidden />{t("webClientSettings")}
          </Link>
        </div>
      </div>
      {error ? (
        <p className="mt-4 text-sm text-kumo-danger" role="alert">{error.message || t("operationFailed")}</p>
      ) : !config ? (
        <p className="mt-4 text-sm text-kumo-subtle" role="status">{t("loading")}</p>
      ) : (
        <div className={`mt-3 grid items-center gap-5 ${ready && config.mobile_config_text ? "xl:grid-cols-[minmax(0,1fr)_15rem]" : ""}`}>
          <div className="min-w-0">
            <p className={`mb-2 text-sm leading-6 ${ready ? "text-kumo-subtle" : "text-kumo-warning"}`}>
              {t(ready ? "desktopImportHint" : "clientSetupRequired")}
            </p>
            <dl className="divide-y divide-kumo-line/60">
              {[...serverFields, ...(ready ? clientFields : [])].map(([field, label]) => {
                const value = config[field]?.trim();
                return (
                  <div key={field} className="grid min-w-0 grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-0.5 py-1.5 text-sm sm:grid-cols-[9rem_minmax(0,1fr)_auto]">
                    <dt className="font-medium text-kumo-subtle">{t(label)}</dt>
                    <dd className="min-w-0">
                      {value ? (
                        <code className="block max-h-12 select-all overflow-auto break-all pr-2 font-mono text-xs leading-6">{value}</code>
                      ) : <span className="text-kumo-subtle">{t("emptyValue")}</span>}
                    </dd>
                    <dd className="col-start-2 row-span-2 row-start-1 sm:col-start-auto sm:row-auto">
                      <Button variant="ghost" size="sm" disabled={!value} onClick={() => void copy(value)}
                        className="min-w-11 justify-center text-kumo-link sm:min-w-8"
                        title={t("copy")} aria-label={`${t("copy")} ${t(label)}`}>
                        <CopySimple size={16} aria-hidden />
                      </Button>
                    </dd>
                  </div>
                );
              })}
            </dl>
          </div>
          {ready && config.mobile_config_text && <MobileCode key={config.mobile_config_text} value={config.mobile_config_text} />}
        </div>
      )}
      {children}
    </section>
  );
}
