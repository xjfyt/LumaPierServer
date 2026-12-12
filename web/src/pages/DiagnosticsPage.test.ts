import { createInstance } from "i18next";
import { beforeAll, expect, it, vi } from "vitest";
import { diagnosticMessages } from "../locales/diagnostics";
import { diagnosticMessage } from "./DiagnosticsPage";

vi.mock("../lib/api", () => ({ apiPost: vi.fn(), apiGet: vi.fn() }));

const i18n = createInstance();
beforeAll(async () => {
  await i18n.init({
    resources: Object.fromEntries(Object.entries(diagnosticMessages)
      .map(([locale, translation]) => [locale, { translation }])),
    interpolation: { escapeValue: false },
  });
});

it("localizes diagnostic messages without changing version strings or missing field names", () => {
  const check = { key: "api_runtime", status: "ok" as const, message: "API runtime is available, version 1.2.3+dev" };
  expect(diagnosticMessage(check, i18n.getFixedT("zh-CN"))).toBe("API 运行正常，版本为 1.2.3+dev。");
  expect(diagnosticMessage(check, i18n.getFixedT("ru"))).toBe("API работает, версия 1.2.3+dev.");
  expect(diagnosticMessage({
    key: "webclient_config", status: "warning", message: "Missing values: relay-server, public-key",
  }, i18n.getFixedT("en"))).toBe("WebClient needs values for relay-server, public-key.");
});

it("keeps endpoint, network detail and HTTP status in command and readiness failures", () => {
  const t = i18n.getFixedT("zh-CN");
  expect(diagnosticMessage({
    key: "id_command_port", status: "error", message: "127.0.0.1:12345 is not reachable: os error 10061",
  }, t)).toBe("无法通过 TCP 连接 127.0.0.1:12345（os error 10061）。");
  expect(diagnosticMessage({
    key: "hbbr_readiness", status: "error", message: "HBBR readiness returned HTTP 503",
  }, t)).toBe("就绪检查返回 HTTP 503。");
});

it("preserves new messages and unknown checks verbatim", () => {
  const t = i18n.getFixedT("ru");
  const message = "Additional check <E_UNKNOWN>\n请检查日志";
  expect(diagnosticMessage({ key: "database", status: "error", message }, t)).toBe(message);
  expect(diagnosticMessage({ key: "other", status: "warning", message: "Port is not configured" }, t))
    .toBe("Port is not configured");
});
