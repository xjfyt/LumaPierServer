import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { useQueryClient } from "@tanstack/react-query";
import { Browser, Desktop } from "@phosphor-icons/react";
import { Button } from "@cloudflare/kumo/components/button";
import { apiPost } from "../lib/api";
import { currentUserQueryKey, getAuthSessionId, mustChangePassword } from "../lib/auth";
import { devicePresence } from "../lib/devicePresence";
import { DevicePreferenceButton } from "./DevicePreferences";
import { type CurrentAccount, lumaPierNativeUri, openWebClientPeer, validConsolePeerId } from "../lib/rustdeskLinks";

export type PeerActionScope = "admin" | "my" | "accessible";

function unavailable(row: Record<string, unknown>, scope: PeerActionScope) {
  if (!validConsolePeerId(row.id)) return "remoteInvalidId";
  // The grants endpoint already filters disabled devices and omits status and row_id.
  if (row.status !== 1 && !(scope === "accessible" && row.status === undefined)) {
    return row.status === 2 ? "remoteDisabled" : "remoteUnknownState";
  }
  const presence = devicePresence(row.last_online_time, row.as_of);
  if (presence === "offline") return "remoteOffline";
  if (presence === "noHeartbeat") return "remoteUnknownState";
}

export function PeerQuickActions({ row, scope, details = false, compact = false }: {
  row: Record<string, unknown>;
  scope: PeerActionScope;
  details?: boolean;
  compact?: boolean;
}) {
  const { t } = useTranslation();
  const hint = useId();
  const [message, setMessage] = useState("");
  const [refreshing, setRefreshing] = useState(false);
  const [opening, setOpening] = useState(false);
  const peerId = String(row.id ?? "");
  const device = [row.alias || row.hostname, peerId].filter(Boolean).join(" · ");
  const rowId = scope !== "accessible" && typeof row.row_id === "number"
    && Number.isSafeInteger(row.row_id) && row.row_id > 0 ? row.row_id : undefined;
  const reason = unavailable(row, scope);
  const client = useQueryClient();
  const session = getAuthSessionId();
  const currentAccount = () => client.getQueryData<CurrentAccount>(currentUserQueryKey(session));
  const native = session && rowId && lumaPierNativeUri(row, currentAccount());

  async function requestRefresh() {
    if (!rowId || refreshing) return;
    setRefreshing(true);
    setMessage("");
    try {
      const base = scope === "admin" ? "/api/admin/peer" : "/api/admin/my/peer";
      await apiPost(base + "/sysinfo-refresh", { row_id: rowId });
      setMessage(t("refreshDeviceInfoSent"));
    } catch {
      setMessage(t("operationFailed"));
    } finally {
      setRefreshing(false);
    }
  }

  async function launchWeb() {
    if (reason || opening) return;
    if (getAuthSessionId() !== session) {
      setMessage(t("remoteLaunchFailed"));
      return;
    }
    setOpening(true);
    setMessage("");
    try {
      await openWebClientPeer(peerId, undefined, rowId);
    } catch {
      setMessage(t("remoteLaunchFailed"));
    } finally {
      setOpening(false);
    }
  }

  function launchNative() {
    if (reason || !native) return;
    if (getAuthSessionId() !== session || mustChangePassword() || native !== lumaPierNativeUri(row, currentAccount())) {
      setMessage(t("remoteLaunchFailed"));
      return;
    }
    const link = document.createElement("a");
    link.href = native;
    link.rel = "noreferrer";
    link.click();
    setMessage(t("remoteNativeHint"));
  }

  const info = reason ? t(reason) : message;
  const buttonClass = compact ? "min-h-8 min-w-8 max-sm:min-h-11 max-sm:min-w-11"
    : "min-h-9 min-w-fit flex-1 justify-center max-sm:min-h-11";
  return (
    <div role="group" aria-label={t("quickActions") + " · " + device}
      title={compact && reason ? info : undefined}
      className="peer-quick-actions flex flex-wrap content-start items-center gap-1.5">
      <Button type="button" size="sm" variant={compact ? "secondary" : "primary"} className={buttonClass}
        disabled={!!reason || opening} aria-busy={opening}
        aria-label={t("remoteWeb") + " · " + device} aria-describedby={info ? hint : undefined}
        onClick={() => void launchWeb()}>
        <Browser size={16} aria-hidden />{t("remoteWeb")}
      </Button>
      {native && (
        <Button type="button" size="sm" variant="secondary" className={buttonClass}
          disabled={!!reason || opening} title={reason || opening ? undefined : t("remoteNativeHint")}
          aria-label={t("remoteNative") + " · " + device} aria-describedby={info ? hint : undefined}
          onClick={launchNative}>
          <Desktop size={16} aria-hidden />{!compact && t("remoteNative")}
        </Button>
      )}
      {!details && scope === "my" && rowId && row.status === 1 && (
        <DevicePreferenceButton key={rowId} row={row} />
      )}
      {details && rowId && (
        <Button type="button" size="sm" variant="ghost" className="min-h-9 max-sm:min-h-11"
          disabled={refreshing} aria-busy={refreshing} onClick={() => void requestRefresh()}>
          {t("refreshDeviceInfo")}
        </Button>
      )}
      {info && <span id={hint} role="status"
        className={compact && reason && reason !== "remoteInvalidId" ? "sr-only"
          : "w-full min-w-full whitespace-normal text-xs leading-5 text-kumo-subtle"}>{info}</span>}
    </div>
  );
}
