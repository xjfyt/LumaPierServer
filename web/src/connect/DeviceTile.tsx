import { CaretRight, Eye } from "@phosphor-icons/react";
import { DeviceSystemIcon } from "../components/DeviceSummary";
import { formatId, type Device } from "./client";
import type { Messages } from "./messages";

export function DeviceTile({ device, recent, watching, text, connect }: {
  device: Device; recent: boolean; watching: boolean; text: Messages; connect: (id: string) => void;
}) {
  // Recent entries are local history, never an indication of present availability.
  const online = recent ? undefined : device.online;
  const id = formatId(device.id);
  const name = device.name.trim();
  const title = [name, id, device.platform].filter(Boolean).join(" · ");
  const cover = Array.from(device.id).reduce((seed, ch) => (seed * 31 + ch.charCodeAt(0)) % 5, 0);
  return (
    <button className="device" onClick={() => connect(device.id)} title={title}
      aria-describedby={watching ? "mode-hint" : undefined} data-online={online}>
      <span className="device-cover" data-color={cover} aria-hidden />
      {online !== undefined && <span className="presence">{online ? text.online : text.offline}</span>}
      <span className="device-identity">
        <strong>{name || id}</strong>
        <span className="device-meta">
          <DeviceSystemIcon os={device.platform} />
          <small>{name ? id : device.platform}
            {name && device.platform && <span className="device-platform"> · {device.platform}</span>}
          </small>
        </span>
      </span>
      {watching ? <Eye aria-label={text.watch}/> : <CaretRight aria-hidden />}
    </button>
  );
}
