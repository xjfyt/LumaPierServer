const fields = ["id_server", "relay_server", "api_server", "ws_host", "ws_id_host", "ws_relay_host", "key"] as const;
type Field = typeof fields[number];
export type WsMode = "auto" | "proxy" | "custom";
export type WebClientConfig = Record<Field, string>;
export type ServerDefaults = WebClientConfig & { managed_fields?: Record<string, string> };
export type ManagedFields = ReadonlySet<Field>;

export function managedFields(source?: ServerDefaults["managed_fields"]): ManagedFields {
  return new Set(fields.filter((field) => typeof source?.[field] === "string" && source[field].length > 0));
}

function hasManagedEndpoint(config: WebClientConfig, managed: ManagedFields) {
  return (managed.has("ws_id_host") && !!config.ws_id_host.trim())
    || (managed.has("ws_relay_host") && !!config.ws_relay_host.trim());
}

export function editableDefaults(config: WebClientConfig, managed: ManagedFields): Partial<WebClientConfig> {
  const patch: Partial<WebClientConfig> = {};
  for (const field of fields) {
    if (field === "ws_host" && hasManagedEndpoint(config, managed)) continue;
    if (!managed.has(field)) patch[field] = config[field];
  }
  return patch;
}

export function webSocketModes(config: WebClientConfig, managed: ManagedFields) {
  const fixedProxy = managed.has("ws_host") && !!config.ws_host.trim();
  const fixedEndpoints = hasManagedEndpoint(config, managed);
  return {
    auto: !fixedProxy && !fixedEndpoints,
    proxy: !fixedEndpoints && (!managed.has("ws_host") || fixedProxy),
    custom: fixedEndpoints || !managed.has("ws_id_host") || !managed.has("ws_relay_host"),
  };
}

// A managed endpoint fixes custom mode, so the hidden fallback must survive the preview and save.
export function configForWsMode(config: WebClientConfig, mode: WsMode, managed: ManagedFields): WebClientConfig {
  return {
    ...config,
    ws_host: mode === "proxy" || managed.has("ws_host") || hasManagedEndpoint(config, managed) ? config.ws_host : "",
    ws_id_host: mode === "custom" || managed.has("ws_id_host") ? config.ws_id_host : "",
    ws_relay_host: mode === "custom" || managed.has("ws_relay_host") ? config.ws_relay_host : "",
  };
}
