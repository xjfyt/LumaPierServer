import type { ReactNode } from "react";
import { Button } from "@cloudflare/kumo/components/button";
import { useKumoToastManager } from "@cloudflare/kumo/components/toast";
import { CopySimple, Folder, Pulse, User } from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import { deviceGroupName, DeviceSystemIcon } from "../components/DeviceSummary";
import { PeerInfoDrawer } from "../components/PeerInfoDrawer";
import { PeerQuickActions } from "../components/PeerQuickActions";
import { copyToClipboard } from "../lib/clipboard";
import { formatUnixSeconds } from "../lib/dateFormat";
import { devicePresence } from "../lib/devicePresence";
import { inventoryFilterButton, inventoryOwner } from "./FleetManagement";
import { fleetLabels } from "./fleetLabels";
import "./InventoryCards.css";

type Device = Record<string, unknown>;

export function InventoryCards({ rows, zone, filter, checkbox, actions }: {
  rows: Device[];
  zone?: string;
  filter: (field: string, value: string) => void;
  checkbox?: (index: number) => ReactNode;
  actions?: (row: Device) => ReactNode;
}) {
  const { t, i18n } = useTranslation();
  const toast = useKumoToastManager();
  const labels = fleetLabels(i18n.language);
  async function copy(id: string) {
    const ok = await copyToClipboard(id);
    toast.add({ title: t(ok ? "copied" : "manualCopy"), variant: ok ? "success" : "error" });
  }

  return (
    <ul lang={i18n.language} className="inventory-cards" aria-label={t("devices")}>
      {rows.map((row, index) => {
        const name = String(row.alias || row.hostname || t("unknownDevice"));
        const id = String(row.id ?? "");
        const owner = inventoryOwner(row, labels.unassigned);
        const system = [row.os, row.version].filter(Boolean).join(" · ") || "—";
        const presence = devicePresence(row.last_online_time, row.as_of);
        return (
          <li key={String(row.row_id ?? id)} className="inventory-device" aria-label={`${name} · ${id}`}>
            <div className="flex items-start gap-2.5">
              <DeviceSystemIcon os={row.os} tile />
              <div className="min-w-0 flex-1">
                <h2 className="truncate font-semibold" title={[row.alias, row.hostname].filter(Boolean).join(" · ")}>
                  {name}
                </h2>
                <p className="mt-0.5 truncate text-xs text-kumo-subtle" title={system}>{system}</p>
              </div>
              <div className="inventory-status">
                <span className="device-presence" data-presence={presence}>{t(presence)}</span>
                {row.status !== 1 && <span className="text-kumo-danger">{t("disabled")}</span>}
              </div>
            </div>
            <div className="my-2 flex min-h-8 items-center gap-2 rounded-lg bg-kumo-elevated px-2.5">
              <span className="text-xs font-medium text-kumo-subtle">ID</span>
              <div className="min-w-0 flex-1">
                <PeerInfoDrawer row={row} scope="admin" compact showDot={false} />
              </div>
              {id && <Button variant="ghost" type="button" size="sm" className="-mr-2 shrink-0 text-kumo-subtle max-sm:size-11"
                title={t("copy")} aria-label={`${t("copy")} ${t("deviceId")} ${id}`} onClick={() => void copy(id)}>
                <CopySimple size={16} aria-hidden />
              </Button>}
            </div>
            <dl className="inventory-meta flex-1 text-xs">
              <div>
                <dt><User size={15} aria-hidden />{labels.owner}</dt>
                <dd>
                  {inventoryFilterButton(filter, labels.narrow, "owner_id", owner.id, owner.name, labels.owner)}
                  {owner.secondary && <span className="text-kumo-subtle">{owner.secondary}</span>}
                </dd>
              </div>
              <div>
                <dt><Folder size={15} aria-hidden />{t("targetDeviceGroup")}</dt>
                <dd>{inventoryFilterButton(filter, labels.narrow, "group_id", row.group_id,
                  deviceGroupName(row, t), t("targetDeviceGroup"))}</dd>
              </div>
              <div>
                <dt><Pulse size={15} aria-hidden />{t("wallHeartbeat")}</dt>
                <dd>{presence === "noHeartbeat" ? "—" : formatUnixSeconds(row.last_online_time, zone)}</dd>
              </div>
            </dl>
            <div className="inventory-actions flex flex-wrap items-center justify-between gap-1.5 border-t border-kumo-line pt-2.5">
              <div className="flex flex-wrap items-center gap-2">{checkbox?.(index)}{actions?.(row)}</div>
              <PeerQuickActions key={id} row={row} scope="admin" compact />
            </div>
          </li>
        );
      })}
    </ul>
  );
}
