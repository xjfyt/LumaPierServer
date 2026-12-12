import { expect, it } from "vitest";
import { configForWsMode, editableDefaults, managedFields, webSocketModes } from "./webClientSettings";

const config = {
  id_server: "id.example.test", relay_server: "relay.example.test", api_server: "https://api.example.test",
  ws_host: "https://proxy.example.test", ws_id_host: "wss://id.example.test", ws_relay_host: "", key: "sample",
};

it("omits managed fields and preserves editable values without submitting environment metadata", () => {
  const managed = managedFields({ api_server: "DEPLOY_API", key: "KEY_FILE", unknown: "OTHER" });
  expect(editableDefaults(config, managed)).toEqual({
    id_server: config.id_server, relay_server: config.relay_server,
    ws_host: config.ws_host, ws_id_host: config.ws_id_host, ws_relay_host: "",
  });
  const all = managedFields(Object.fromEntries(Object.keys(config).map((field) => [field, "managed"])));
  expect(editableDefaults(config, all)).toEqual({});
});

it("keeps required WebSocket routes in previews while allowing compatible modes", () => {
  const proxy = managedFields({ ws_host: "BASE" });
  expect(webSocketModes(config, proxy)).toEqual({ auto: false, proxy: true, custom: true });
  expect(configForWsMode(config, "custom", proxy)).toEqual(config);
  const explicit = managedFields({ ws_id_host: "ID_HOST" });
  expect(webSocketModes(config, explicit)).toEqual({ auto: false, proxy: false, custom: true });
  expect(configForWsMode(config, "custom", explicit)).toEqual(config);
  expect(editableDefaults(config, explicit)).not.toHaveProperty("ws_host");
  expect(editableDefaults(config, explicit)).toHaveProperty("ws_relay_host", "");
});

it("disables saving when the only unmanaged field is the hidden fallback proxy", () => {
  const managed = managedFields({
    id_server: "ID", relay_server: "RELAY", api_server: "API", key: "KEY_FILE",
    ws_id_host: "WS_ID_HOST", ws_relay_host: "WS_RELAY_HOST",
  });
  const preview = configForWsMode({ ...config, ws_relay_host: "wss://relay.example.test" }, "custom", managed);
  expect(preview.ws_host).toBe(config.ws_host);
  expect(editableDefaults(preview, managed)).toEqual({});
});

it("keeps all fields editable for browser overrides and older servers", () => {
  const local = managedFields();
  expect(webSocketModes(config, local)).toEqual({ auto: true, proxy: true, custom: true });
  expect(editableDefaults(config, local)).toEqual(config);
  expect(configForWsMode(config, "auto", local)).toEqual({ ...config, ws_host: "", ws_id_host: "" });
});
