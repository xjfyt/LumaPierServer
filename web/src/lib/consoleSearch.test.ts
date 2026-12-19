import { describe, expect, it } from "vitest";
import { searchConsole } from "./consoleSearch";

const nav = [
  { key: "deviceAccess", items: [{ key: "devices", to: "/peers" }] },
  { key: "audit", items: [
    { key: "loginLogs", to: "/login_log" },
    { key: "auditConn", to: "/audit_conn" },
  ] },
];
const messages: Record<string, string> = {
  deviceAccess: "设备与访问", devices: "设备", deviceWall: "状态墙", deviceWatchWall: "关注墙",
  audit: "审计", loginLogs: "登录日志", auditConn: "连接审计",
  databaseBackups: "备份", accountSecurity: "账号安全", relayServer: "中继服务器",
};
const label = (key: string) => messages[key] || key;
const routes = (query: string, sections = nav) => searchConsole(sections, query, label).map((item) => item.to);

describe("console search", () => {
  it("includes only visible navigation and expands the admin device route in place", () => {
    expect(routes("")).toEqual(["/peers", "/peers?view=wall", "/peers?view=watch", "/login_log", "/audit_conn"]);
    const restricted = [...nav.slice(1), { key: "mySpace", items: [{ key: "myPeers", to: "/my/peer" }] }];
    for (const query of ["设备", "状态墙", "关注墙", "123456", "#Office", "selfSignedClients"]) {
      expect(routes(query, restricted)).toEqual([]);
    }
  });

  it("ranks direct page titles ahead of group matches and handles partial multilingual queries", () => {
    expect(routes("审计")).toEqual(["/audit_conn", "/login_log"]);
    expect(routes("设备 关注")).toEqual(["/peers?view=watch"]);
    expect(routes("登志")).toEqual(["/login_log"]);
    expect(routes("LOGIN_lo")).toEqual(["/login_log"]);
    expect(searchConsole(nav, "ОТЧЕТ", (key) => key === "auditConn" ? "Отчёт" : key)[0].to).toBe("/audit_conn");
    expect(routes("无匹配结果")).toEqual([]);
  });

  it("exposes nested destinations only for a visible parent and matching search", () => {
    const context = [{ key: "systemOps", items: [
      { key: "systemSettings", to: "/settings" }, { key: "serverCommands", to: "/serverCmd" }, { key: "myInfo", to: "/my" },
    ] }];
    expect(routes("", context)).toEqual(["/settings", "/serverCmd", "/my"]);
    for (const [query, to] of [
      ["备份", "/settings?tab=backups"], ["ldap", "/settings?tab=ldap"],
      ["中继", "/serverCmd"], ["账号安全", "/my#account-security"],
    ]) {
      expect(routes(query, context)).toEqual([to]);
      expect(routes(query)).toEqual([]);
    }
  });

  it("offers a list lookup for formatted IDs without sending normal search text to a URL", () => {
    expect(routes(" 001 234 567 ")).toEqual(["/peers?id=001234567"]);
    expect(routes("Desk-01")).toEqual(["/peers?id=Desk-01"]);
    expect(routes("#Desk-Alpha")).toEqual(["/peers?id=Desk-Alpha"]);
    for (const input of ["unmatched", "1&group_id=2", "#custom id", "#" + "x".repeat(65)]) {
      expect(routes(input)).toEqual([]);
    }
  });
});
