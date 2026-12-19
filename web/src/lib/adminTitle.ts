import { useEffect } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { apiGet } from "./api";

interface PublicAdminConfig {
  title?: string;
  timezone?: string;
  audit_timezone?: string;
  logo_url?: string | null;
}

export const defaultLogo = `${import.meta.env.BASE_URL}lumapier.svg`;

export function consoleTitle(title: string | undefined, fallback: string) {
  const name = title?.trim();
  return !name || ["RustDesk Console", "LumaPier Console", "LumaPierServer"].includes(name) ? fallback : name;
}

export function usePublicAdminConfig() {
  return useQuery({
    queryKey: ["public-admin-config"],
    queryFn: () => apiGet<PublicAdminConfig>("/api/admin/config/admin"),
    staleTime: 5 * 60 * 1000,
  });
}

export function useAppBranding() {
  const { t } = useTranslation();
  const config = usePublicAdminConfig();
  const customLogo = config.data?.logo_url;
  return {
    title: consoleTitle(config.data?.title, t("appTitle")),
    logoUrl: customLogo || defaultLogo,
    largeLogoUrl: customLogo || defaultLogo,
    faviconUrl: customLogo || defaultLogo,
  };
}

export function AppFaviconController() {
  const { faviconUrl } = useAppBranding();

  useEffect(() => {
    const favicon = document.querySelector<HTMLLinkElement>("#console-favicon");
    if (favicon) favicon.href = faviconUrl;
  }, [faviconUrl]);

  return null;
}

export function AppTitle({ pageTitle }: { pageTitle?: string }) {
  const { title } = useAppBranding();

  useEffect(() => {
    document.title = pageTitle ? `${pageTitle} | ${title}` : title;
  }, [pageTitle, title]);

  return null;
}
