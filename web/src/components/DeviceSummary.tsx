import { AndroidLogo, AppleLogo, Desktop, LinuxLogo, WindowsLogo } from "@phosphor-icons/react";
import type { ColumnDef } from "../resource/types";

export function DeviceSystemIcon({ os, tile = false }: { os: unknown; tile?: boolean }) {
  const platform = String(os ?? "").toLowerCase();
  const Icon = /windows|^win(32|64)?$/.test(platform) ? WindowsLogo
    : /macos|mac os|ios|darwin|ipados/.test(platform) ? AppleLogo
    : platform.includes("android") ? AndroidLogo
    : /linux|ubuntu|debian|fedora|centos|red hat|arch linux/.test(platform) ? LinuxLogo
    : Desktop;
  if (tile) {
    const color = Icon === AndroidLogo ? "light-dark(#0c816f, #55d7b7)"
      : Icon === LinuxLogo ? "light-dark(#b6640d, #ffbc74)"
      : Icon === AppleLogo ? "light-dark(#555eb6, #b1b5ff)" : "var(--text-color-kumo-brand)";
    return (
      <span aria-hidden className="grid size-11 shrink-0 place-items-center rounded-xl"
        style={{ color, backgroundColor: "color-mix(in srgb, currentColor 11%, transparent)" }}>
        <Icon size={26} weight={Icon === LinuxLogo ? "duotone" : "fill"} />
      </span>
    );
  }
  return <Icon size={20} className="shrink-0 text-kumo-brand" aria-hidden />;
}

export function deviceGroupName(row: Record<string, unknown>, t: (key: string) => string) {
  if (typeof row.group_name === "string" && row.group_name.trim()) return row.group_name;
  return Number(row.group_id) === 0 ? t("groupUnassigned") : String(row.group_id ?? "—");
}

function Pair({ primary, secondary }: { primary: unknown; secondary: unknown }) {
  const first = String(primary || "—");
  const second = String(secondary || "—");
  return (
    <div className="max-w-44 leading-5">
      <div className="truncate" title={first}>{first}</div>
      <div className="truncate text-xs text-kumo-subtle" title={second}>{second}</div>
    </div>
  );
}

export const deviceSummaryColumns: ColumnDef[] = [
  {
    key: "alias", label: "deviceNameColumn",
    render: (row) => <Pair primary={row.alias} secondary={row.hostname} />,
  },
  {
    key: "os", label: "deviceSystemColumn",
    render: (row) => (
      <div className="flex items-center gap-2">
        <DeviceSystemIcon os={row.os} />
        <Pair primary={row.os} secondary={row.version} />
      </div>
    ),
  },
  {
    key: "username", label: "deviceUserColumn",
    render: (row) => <Pair primary={row.username} secondary={row.last_online_ip} />,
  },
  {
    key: "group_id", label: "targetDeviceGroup",
    render: (row, t) => {
      const name = deviceGroupName(row, t);
      return <div className="max-w-36 truncate" title={name}>{name}</div>;
    },
  },
];
