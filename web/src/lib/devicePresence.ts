export type DevicePresence = "online" | "offline" | "noHeartbeat";

export function devicePresence(lastHeartbeat: unknown, asOf?: unknown): DevicePresence {
  const timestamp = typeof lastHeartbeat === "string" ? Number(lastHeartbeat) : lastHeartbeat;
  if (typeof timestamp !== "number" || !Number.isFinite(timestamp) || timestamp <= 0) {
    return "noHeartbeat";
  }
  // Match the server's filter cutoff. Older servers omit the snapshot time.
  const now = typeof asOf === "number" && Number.isSafeInteger(asOf) && asOf > 0
    ? asOf : Math.floor(Date.now() / 1000);
  return now - timestamp <= 90 ? "online" : "offline";
}
