export const channels = {
  webhook: "notificationChannelWebhook",
  ntfy: "notificationChannelNtfy",
  bark: "notificationChannelBark",
  server_chan: "notificationChannelServerChan",
} as const;

export const deliveryStates = {
  pending: "deliveryPending",
  sending: "deliverySending",
  success: "auditSuccess",
  failed: "auditFailed",
} as const;

const deliveryEvents = {
  "device.online": "online",
  "device.offline": "offline",
  "webhook.test": "notificationTestDelivery",
};

const errorHints = {
  http: "deliveryHttp",
  timeout: "deliveryTimeout",
  connection: "deliveryConnection",
  destination: "deliveryDestination",
  provider: "deliveryProvider",
  expired: "deliveryExpired",
  unknown: "deliveryUnknownError",
};

export interface DeliverySummary {
  id: number;
  subscription_id: number;
  subscription_name?: string | null;
  channel?: string;
  event_type: string;
  event_id: string;
  status: string;
  status_code: number;
  attempt: number;
  error: string;
  delivered_at: number;
  next_retry_at?: number | null;
  created_at?: string | null;
  updated_at?: string | null;
}

export function maskedNotificationHost(value: string) {
  try {
    const { hostname, protocol } = new URL(value);
    if (!hostname || !["https:", "http:"].includes(protocol)) return "";
    if (hostname.startsWith("[")) return "[…]";
    if (/^\d{1,3}(\.\d{1,3}){3}$/.test(hostname)) return `${hostname.split(".")[0]}.…`;
    const suffix = hostname.includes(".") ? hostname.slice(hostname.lastIndexOf(".")) : "";
    return `${hostname.slice(0, 2)}…${suffix.length <= 8 ? suffix : ""}`;
  } catch {
    return "";
  }
}

export function validRuleFilter(value: string) {
  return !value || (/^[1-9]\d{0,9}$/.test(value) && Number(value) <= 2147483647);
}

function label(map: Record<string, string>, value: string) {
  return Object.hasOwn(map, value) ? map[value] : undefined;
}

// Old servers may ignore summary=true. Only keep display fields and known error categories.
export function summarizeDelivery(row: DeliverySummary) {
  const test = row.event_type === "webhook.test";
  const retrying = !test && row.status === "pending" && row.attempt > 0 && Number(row.next_retry_at) > 0;
  return {
    id: row.id,
    rule: row.subscription_id,
    name: row.subscription_name,
    channel: label(channels, row.channel ?? "webhook"),
    event: label(deliveryEvents, row.event_type),
    eventId: /^evt_[a-f\d]{8}(?:-[a-f\d]{4}){3}-[a-f\d]{12}$/i.test(row.event_id) ? row.event_id : "",
    status: retrying ? "deliveryRetry" : label(deliveryStates, row.status),
    attempt: Number.isSafeInteger(row.attempt) && row.attempt >= 0 ? row.attempt : null,
    http: Number.isInteger(row.status_code) && row.status_code >= 100 && row.status_code <= 599 ? row.status_code : null,
    created: row.created_at,
    updated: row.updated_at,
    completed: row.delivered_at > 0 ? row.delivered_at : null,
    retryAt: retrying ? row.next_retry_at : null,
    error: row.error ? label(errorHints, row.error) ?? "deliveryUnknownError" : undefined,
    next: row.status === "failed" ? (test ? "deliveryTestStopped" : "deliveryStopped")
      : row.status === "success" ? "deliveryAccepted" : retrying ? "deliveryAutoRetry" : undefined,
  };
}
