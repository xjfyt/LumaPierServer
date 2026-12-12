export type DevicePresence = "online" | "offline" | "noHeartbeat";

export function devicePresence(lastHeartbeat: unknown, now = Date.now() / 1000): DevicePresence {
  const timestamp = typeof lastHeartbeat === "string" ? Number(lastHeartbeat) : lastHeartbeat;
  if (typeof timestamp !== "number" || !Number.isFinite(timestamp) || timestamp <= 0) {
    return "noHeartbeat";
  }
  return now - timestamp <= 90 ? "online" : "offline";
}
