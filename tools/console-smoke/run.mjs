// Run only against the disposable QA service. No browser data, screenshots or account details are exported.
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { json, text } from "node:stream/consumers";
import { setTimeout as wait } from "node:timers/promises";
import { TOTP } from "otpauth";
import { chromium } from "playwright-core";
import { verifyWebClient } from "./web-client.mjs";

const port = process.env.LUMAPIER_QA_PORT ?? "33114";
const origin = `http://127.0.0.1:${port}`;
const chrome = process.env.CHROME_BIN;
const mailpit = process.env.LUMAPIER_QA_MAILPIT === "1";
const skipMail = process.env.LUMAPIER_QA_SKIP_MAIL === "1";
if (process.env.LUMAPIER_CONSOLE_QA !== "1" || !["21114", "33114"].includes(port) || !chrome ||
    process.env.DEBUG || process.env.PWDEBUG || (mailpit && skipMail)) {
  console.error("Requires explicit LUMAPIER_CONSOLE_QA=1, CHROME_BIN, an isolated QA port and no browser debugging.");
  process.exit(2);
}

const randomName = () => "qa" + randomBytes(7).toString("hex");
const account = () => ({ name: randomName(), password: randomBytes(24).toString("base64url") + "!8zA" });
const admin = account(), member = account();
const team = randomName(), devices = randomName();
const button = (root, name) => root.getByRole("button", { name, exact: true });
const field = (root, name) => root.getByLabel(name, { exact: true });
const check = (root, name) => root.getByRole("checkbox", { name, exact: true });
const row = (page, text) => page.locator("tbody tr").filter({ hasText: text });
const dialog = (page) => page.locator('.admin-dialog-panel[role="dialog"]');
const finish = async (page, action = "保存") => {
  await button(dialog(page), action).click();
  await dialog(page).waitFor({ state: "hidden" });
};
const go = async (page, path) => {
  await page.goto(origin + "/_admin/#/" + path);
  await page.locator("#main-content").waitFor();
};
const getJson = async (url) => {
  const response = await fetch(url, { redirect: "error", signal: AbortSignal.timeout(8000) });
  assert.ok(response.ok);
  return response.json();
};

let errors = 0;
let stage = "verify empty instance";
async function newPage(browser) {
  const page = await browser.newPage({ locale: "zh-CN", viewport: { width: 1440, height: 960 }, serviceWorkers: "block" });
  page.setDefaultTimeout(15_000);
  page.on("pageerror", () => errors++);
  page.on("response", (response) => { if (response.status() >= 400) errors++; });
  await page.route("**/*", (route) => {
    if (new URL(route.request().url()).origin === origin) return route.continue();
    errors++;
    return route.abort();
  });
  await page.goto(origin + "/_admin/#/login");
  return page;
}

async function signIn(page, user) {
  await field(page, "用户名").fill(user.name);
  await field(page, "密码").fill(user.password);
  await button(page, "登录").click();
}

async function initialize(page) {
  stage = "administrator initialization and optional authenticator enrollment";
  await button(page, "创建管理员").waitFor();
  await field(page, "用户名").fill(admin.name);
  await field(page, "密码").fill(admin.password);
  await field(page, "确认密码").fill(admin.password);
  await button(page, "创建管理员").click();
  const setup = button(page, "设置 2FA");
  await setup.or(page.locator("#main-content")).first().waitFor();
  assert.equal(await setup.isVisible(), process.env.LUMAPIER_QA_REQUIRE_TOTP === "1");
  if (await setup.isVisible()) {
    await setup.click();
    const otp = new TOTP({ secret: (await page.locator(".auth-panel code").innerText()).trim() });
    const code = page.locator('input[autocomplete="one-time-code"]');
    if (otp.remaining() < 4000) await wait(otp.remaining() + 500);
    const enrolled = otp.counter();
    await code.fill(otp.generate());
    await button(page, "启用 2FA").click();
    await button(page, "登录").waitFor();
    if (otp.counter() === enrolled) await wait(otp.remaining() + 1000);
    await signIn(page, admin);
    await button(page, "验证并登录").waitFor();
    await code.fill(otp.generate());
    await button(page, "验证并登录").click();
  }
  await page.waitForURL("**/#/overview");
  // The workspace shortcuts are another navigation landmark with overlapping links.
  const navigation = page.getByRole("navigation", { name: "主导航", exact: true });
  await navigation.locator('a[href="#/overview"][aria-current="page"]').waitFor();
  await page.getByRole("heading", { name: "管理工作台", exact: true, level: 1 }).waitFor();
  for (const path of ["peers", "active_connection", "device-admission", "users", "groups", "admin-roles"]) {
    assert.ok(await navigation.locator(`a[href="#/${path}"]`).isVisible(), path);
  }
  const deployments = button(navigation, "策略与部署");
  assert.equal(await deployments.getAttribute("aria-expanded"), "false");
  await deployments.click();
  const history = navigation.locator('a[href="#/deployment_tokens/events"]');
  await history.waitFor();
  await deployments.click();
  await history.waitFor({ state: "hidden" });
  if (process.env.LUMAPIER_QA_REQUIRE_TOTP !== "1") {
    const reminder = page.getByText(/二次验证为可选项/);
    await reminder.waitFor();
    await button(page, "本次跳过").click();
    await reminder.waitFor({ state: "hidden" });
    console.log("PASS  fresh administrator entered the console without enrolling in 2FA");
  }
  const [setupConfig] = await Promise.all([
    page.waitForResponse((response) => new URL(response.url()).pathname === "/api/admin/config/deployment"),
    button(page, "客户端接入").click(),
  ]);
  const { data: config } = await setupConfig.json();
  if (config.id_server?.trim() && config.key?.trim() && config.mobile_config_text) {
    const image = page.getByRole("img", { name: "RustDesk 移动端服务端配置二维码" });
    await image.waitFor();
    await image.evaluate((img) => img.decode());
    assert.equal(await image.evaluate((img) => img.src.startsWith("data:image/png;") && img.naturalWidth === 384), true);
    console.log("PASS  mobile setup QR rendered locally");
  }
  await button(dialog(page), "关闭").click();
  await dialog(page).waitFor({ state: "hidden" });
  console.log("PASS  management hub, administrator navigation and client setup");
}

async function verifyOverview(page) {
  const dataAfter = async (path, key, value, target) => {
    const [response] = await Promise.all([
      page.waitForResponse((r) => {
        const url = new URL(r.url());
        return url.pathname === "/api/admin/" + path && url.searchParams.get(key) === value;
      }),
      target.click(),
    ]);
    const result = await response.json();
    assert.equal(result.code, 0);
    return result.data;
  };
  stage = "daily activity and local CSV";
  const chart = page.getByRole("group", { name: "桌面会话", exact: true }).getByRole("link");
  await chart.nth(6).waitFor();
  assert.equal(await chart.count(), 7);
  assert.equal(await button(page, "7 天").getAttribute("aria-pressed"), "true");
  const { activity } = await dataAfter("overview", "days", "30", button(page, "30 天"));
  assert.equal(activity.length, 30);
  await chart.nth(29).waitFor();
  await chart.last().focus();
  await page.keyboard.press("Home");
  assert.equal(await chart.first().evaluate((el) => document.activeElement === el), true);
  await page.keyboard.press("ArrowRight");
  const day = activity[1].day;
  assert.equal(await page.locator(".daily-chart a:focus").getAttribute("href"), `#/audit_conn?from=${day}&to=${day}`);
  assert.equal(await page.getByText("会话合计", { exact: false }).count(), 1);
  await button(page, "登录账号").click();
  assert.equal(await page.getByText("会话合计", { exact: false }).count(), 0);
  await button(page, "桌面会话").click();
  const [csv] = await Promise.all([page.waitForEvent("download"), button(page, "导出每日汇总 CSV").click()]);
  try {
    assert.equal(csv.suggestedFilename(), `activity-${activity[0].day}-${activity.at(-1).day}.csv`);
    const [header, ...lines] = (await text(await csv.createReadStream())).trim().split(/\r?\n/);
    assert.equal(header, '"日期","桌面会话","主控设备","被控设备","登录账号"');
    assert.deepEqual(lines, activity.map(({ day, sessions, controllers, devices, logins }) =>
      [day, sessions, controllers, devices, logins].join(",")));
  } finally {
    await csv.delete();
  }
  stage = "keyboard search and escape";
  await page.keyboard.press("Control+k");
  const search = dialog(page).getByRole("combobox");
  await search.fill("关注墙");
  await dialog(page).getByRole("option", { name: /关注墙/, selected: true }).waitFor();
  await search.press("Escape");
  await dialog(page).waitFor({ state: "hidden" });
  assert.equal(new URL(page.url()).hash, "#/overview");

  stage = "device check and saved filter restoration";
  const data = await dataAfter("peer/list", "inspection", "stale", page.getByRole("link", { name: /离线超过 7 天/ }));
  assert.ok(data.inspection === "stale" && data.total === 0);
  const layout = page.getByRole("group", { name: "设备视图", exact: true });
  await layout.getByRole("button", { name: "卡片", exact: true, pressed: true }).waitFor();
  const empty = page.getByText("没有匹配的记录", { exact: true });
  await empty.waitFor();
  const views = page.getByRole("button", { name: /^常用视图/ });
  await views.click();
  await field(dialog(page), "为当前视图命名").fill("巡检");
  await finish(page);
  await dataAfter("peer/list", "inspection", null, button(page, "清除筛选"));
  await page.getByText("暂无数据", { exact: true }).waitFor();
  await views.click();
  await dataAfter("peer/list", "inspection", "stale", button(dialog(page), "应用视图「巡检」"));
  await dialog(page).waitFor({ state: "hidden" });
  await empty.waitFor();
  await page.getByText("离线超过 7 天", { exact: true }).waitFor();
  stage = "repeated navigation to the same watch wall URL";
  for (let i = 0; i < 2; i++) {
    await page.keyboard.press("Control+k");
    await search.fill("关注墙");
    await search.press("Enter");
    await dialog(page).waitFor({ state: "hidden" });
    await page.getByRole("button", { name: "关注墙", exact: true, pressed: true }).waitFor();
    await button(page, "列表").click();
  }
  console.log("PASS  7 and 30 day activity, local CSV, keyboard search, device check and saved view");
}

async function verifyBackup(page, bytes) {
  stage = "PostgreSQL backup status";
  const [response] = await Promise.all([
    page.waitForResponse((r) => new URL(r.url()).pathname === "/api/admin/backups" && r.request().method() === "GET"),
    go(page, "settings?tab=backups"),
  ]);
  const { data } = await response.json();
  assert.equal(data.database, "postgresql");
  assert.equal(data.sqlite, false);
  const summary = data.deployment_backup;
  assert.deepEqual(Object.keys(summary).sort(), ["bytes", "finished_at", "status"]);
  assert.equal(summary.status, "verified");
  assert.equal(summary.bytes, Number(bytes));
  assert.ok(Number.isFinite(Date.parse(summary.finished_at)));
  const section = page.locator("#remote-backup");
  if (process.env.LUMAPIER_QA_FAILED_BACKUP === "1") {
    const failure = data.deployment_backup_failure;
    assert.deepEqual(Object.keys(failure).sort(), ["failed_at", "stage", "status"]);
    assert.equal(failure.status, "failed");
    assert.equal(failure.stage, "archive");
    assert.ok(Date.parse(failure.failed_at) >= Date.parse(summary.finished_at));
    await section.getByText("最近已校验的归档", { exact: true }).waitFor();
    await section.getByRole("alert").getByText("最近一次备份任务未成功完成", { exact: true }).waitFor();
    assert.ok((await section.getByRole("alert").innerText()).includes("创建归档"));
    console.log("PASS  latest archive attempt failed and last checked backup remains visible");
  } else {
    await section.getByText("上次备份已校验", { exact: true }).waitFor();
  }
  assert.equal(await section.locator("time").getAttribute("datetime"), summary.finished_at);
  assert.ok((await section.innerText()).includes(new Intl.NumberFormat("zh-CN").format(summary.bytes)));
  assert.equal(await section.getByRole("button").count(), 1);
  await button(section, "刷新").waitFor();
  console.log("PASS  verified PostgreSQL backup shown read-only without paths or credentials");
}

async function verifyStorage(page) {
  stage = "PostgreSQL and application storage diagnostics";
  await go(page, "diagnostics");
  const [response] = await Promise.all([
    page.waitForResponse((r) => new URL(r.url()).pathname === "/api/admin/diagnostics/run"),
    button(page, "运行诊断").click(),
  ]);
  const { data } = await response.json();
  const { database_bytes, threshold_mib, volumes } = data.capacity;
  assert.ok(Number.isSafeInteger(database_bytes) && database_bytes > 0 && threshold_mib > 0);
  assert.deepEqual(volumes.map((v) => v.kind).sort(), ["api", "configuration", "recordings", "runtime", "signal", "uploads"]);
  for (const v of volumes) {
    assert.ok(Number.isSafeInteger(v.available_bytes) && v.available_bytes >= 0 && v.total_bytes > 0);
    assert.equal(v.status, v.available_bytes < threshold_mib * 1048576 ? "low" : "ok");
  }
  const low = volumes.some((v) => v.status === "low");
  assert.equal(data.checks.find((c) => c.key === "storage_capacity")?.status, low ? "warning" : "ok");
  const section = page.locator("section").filter({ has: page.getByRole("heading", { name: "存储容量", exact: true }) });
  await section.getByText("PostgreSQL 数据库占用", { exact: true }).waitFor();
  const [download] = await Promise.all([
    page.waitForEvent("download"),
    button(page, "下载脱敏诊断报告").click(),
  ]);
  assert.equal(download.suggestedFilename(), "lumapier-diagnostics.json");
  const report = await json(await download.createReadStream());
  await download.delete();
  assert.deepEqual(report, {
    generated_at: new Date(data.generated_at).toISOString(), summary: data.summary,
    checks: data.checks.map(({ key, status, elapsed_ms }) => ({ key, status, elapsed_ms })),
    omitted_checks: 0,
    capacity: { database_bytes, threshold_mib, volumes: volumes.map(({ kind, status, available_bytes, total_bytes }) =>
      ({ kind, status, available_bytes, total_bytes })), omitted_volumes: 0 },
  });
  console.log("PASS  local diagnostic export contains only measurements and known status fields");
  assert.equal(await section.locator("details[open]").count(), low ? 1 : 0);
  if (!low) await section.locator("summary").click();
  assert.equal(await section.locator("li:visible").count(), volumes.length);
  await page.setViewportSize({ width: 390, height: 844 });
  assert.ok(await section.evaluate((s) => s.scrollWidth <= s.clientWidth + 2));
  await page.setViewportSize({ width: 1440, height: 960 });
  console.log("PASS  PostgreSQL size and storage capacity, six directories, low space:", low);
}

async function grants(page) {
  stage = "user and groups";
  const panel = dialog(page);
  for (const [path, name] of [["groups", team], ["device_groups", devices], ["users", member.name]]) {
    await go(page, path);
    await button(page, "新建").click();
    if (path === "users") {
      await field(panel, "用户名").fill(name);
      await field(panel, "密码").fill(member.password);
    } else await field(panel, "名称").fill(name);
    await finish(page);
    await row(page, name).waitFor();
  }
  stage = "user group move and recheck";
  assert.ok(await row(page, admin.name).getByRole("checkbox", { name: /^选择移组/ }).isDisabled());
  await row(page, member.name).getByRole("checkbox", { name: /^选择移组/ }).click();
  await button(page, "批量移组").click();
  const target = panel.getByRole("combobox");
  const option = target.locator("option").filter({ hasText: team });
  await option.waitFor({ state: "attached" });
  await target.selectOption(await option.getAttribute("value"));
  await panel.getByText("将移动 1 项，跳过已在目标组中的 0 项。", { exact: true }).waitFor();
  const [moved] = await Promise.all([
    page.waitForResponse((r) => new URL(r.url()).pathname === "/api/admin/user/batch-group"),
    finish(page, "确认移组（1 项）"),
  ]);
  assert.equal((await moved.json()).data.updated, 1);
  await row(page, member.name).getByText(team, { exact: true }).waitFor();
  console.log("PASS  group move confirmation, protected administrator and refreshed membership");
  stage = "direct grant and reciprocal revocation";
  await button(row(page, member.name), "连接权限").click();
  await panel.getByText("预览连接权限", { exact: true }).click();
  await field(panel, "设备 ID").fill("qa-empty-target");
  await button(panel, "检查权限").click();
  await panel.getByText("拒绝连接。设备已禁用或不存在。").waitFor();
  await check(panel, devices).click();
  await finish(page);
  const verifyRevocation = await verifyWebClient(page, {
    origin, member, devices, go, button, dialog, finish, stage: (name) => { stage = name; },
  });
  await go(page, "device_groups");
  await button(row(page, devices), "连接权限").click();
  await panel.getByRole("combobox").selectOption("2");
  assert.ok(await check(panel, member.name).isChecked());
  await check(panel, member.name).click();
  await button(panel, "核对变更").click();
  await finish(page, "确认变更");
  await verifyRevocation();
  await go(page, "users");
  await button(row(page, member.name), "连接权限").click();
  assert.ok(!await check(panel, devices).isChecked());
  await finish(page, "取消");
  console.log("PASS  personal authorization, device group and revocation");
}

async function verifyMember(browser, delegated) {
  stage = delegated ? "delegated Console routes" : "ordinary read-only device list";
  const page = await newPage(browser);
  await signIn(page, member);
  if (delegated) {
    await page.waitForURL("**/#/console-audit");
    for (const [path, heading] of [
      ["peers", "设备"], ["delegated-admin", "委派管理"], ["audit_conn", "连接审计"],
      ["audit_file", "文件审计"], ["audit_alarm", "安全告警"], ["login_log", "登录日志"],
    ]) {
      await go(page, path);
      await page.getByRole("heading", { name: heading, exact: true, level: 1 }).waitFor();
      assert.equal(new URL(page.url()).hash, "#/" + path);
      assert.equal(await button(page, "删除").count(), 0);
    }
    assert.equal(await page.locator('nav a[href="#/admin-roles"]').count(), 0);
  } else {
    await page.waitForURL("**/#/my/peer");
    await page.locator('nav a[href="#/my/peer"][aria-current="page"]').waitFor();
    assert.equal(await page.locator('nav a[href="#/overview"], nav a[href="#/users"], nav a[href="#/peers"]').count(), 0);
    const [response] = await Promise.all([
      page.waitForResponse((r) => new URL(r.url()).pathname === "/api/admin/my/peer/accessible/list"),
      page.getByRole("link", { name: "可连接设备" }).click(),
    ]);
    const result = await response.json();
    assert.equal(result.code, 0);
    assert.ok(result.data.list.every((item) => !("uuid" in item || "last_online_ip" in item || "username" in item)));
    assert.equal(await button(page, "编辑").count(), 0);
    await page.setViewportSize({ width: 390, height: 844 });
    await button(page, "更多筛选").click();
    assert.ok(await page.locator("#main-content").evaluate((main) => main.scrollWidth <= main.clientWidth + 2));
    await page.setViewportSize({ width: 1440, height: 960 });
  }
  await button(page, "退出登录").click();
  await page.waitForURL("**/#/login");
  await page.close();
  console.log("PASS  " + stage);
}

async function editPermissions(page, name) {
  stage = "custom role review, saved scope and permission removal";
  const panel = dialog(page);
  await go(page, "admin-roles");
  const item = row(page, name);
  await button(item, "编辑").click();
  await field(panel, "权限范围").selectOption("custom");
  assert.ok(await field(panel, "资源范围").isDisabled());
  assert.ok(await check(panel, "查看设备").isChecked() && await check(panel, "查看设备").isDisabled());
  await check(panel, "查看设备组").click();
  await button(panel, "核对变更").click();
  await panel.getByText(/全部 1 名现有成员/).waitFor();
  assert.ok((await panel.innerText()).includes(devices));
  await button(panel, "返回编辑").click();
  assert.ok(await check(panel, "查看设备组").isChecked());
  await button(panel, "核对变更").click();
  await finish(page, "确认变更");
  await item.getByText(/自定义权限/).first().waitFor();
  await button(item, "编辑").click();
  assert.ok(await check(panel, "查看设备组").isChecked());
  await check(panel, devices).waitFor();
  assert.ok(await check(panel, devices).isChecked());
  await button(panel, "清空权限").click();
  await button(panel, "核对变更").click();
  await panel.getByText(/全部 1 名现有成员/).waitFor();
  await finish(page, "确认变更");
  await item.getByText(/尚未分配权限/).first().waitFor();
  console.log("PASS  edited custom permissions, retained group and cleared rights without dropping membership");
}

async function roles(browser, page) {
  stage = "role creation and assignment";
  const panel = dialog(page);
  const roles = ["audit", "devices", "users", "control"].map((scope) => ({
    path: scope === "control" ? "control-roles" : "admin-roles", scope, name: randomName(),
  }));
  for (const { path, scope, name } of roles) {
    await go(page, path);
    await button(page, "新建角色").click();
    await field(panel, "名称").fill(name);
    if (scope === "control") {
      await check(panel, "禁止文件传输").click();
      await check(panel, "禁止访问终端").click();
      assert.equal(await panel.getByRole("checkbox").count(), 13);
    } else {
      await field(panel, "权限范围").selectOption(scope);
      if (scope !== "audit") await check(panel, scope === "devices" ? devices : team).click();
    }
    await finish(page);
    await button(row(page, name), "成员").click();
    await button(panel, "分配用户").click();
    await check(panel, member.name).click();
    await button(panel, "分配用户").last().click();
    await button(panel, "移除成员").waitFor();
    await check(panel, member.name).waitFor();
    await finish(page, "关闭");
  }
  stage = "effective control restrictions";
  await go(page, "users");
  await button(row(page, member.name), "主控权限").click();
  const current = panel.getByText("当前生效的限制", { exact: true }).locator("..").locator("dd");
  const inherited = "禁止文件传输 · 禁止访问终端";
  const combined = "禁止剪贴板 · " + inherited;
  assert.equal(await current.innerText(), inherited);
  assert.equal(await panel.getByRole("switch").count(), 13);
  await panel.getByRole("switch", { name: "禁止剪贴板" }).click();
  await panel.getByText(combined, { exact: true }).waitFor();
  assert.equal(await current.innerText(), inherited);
  await finish(page);
  await button(row(page, member.name), "主控权限").click();
  assert.equal(await current.innerText(), combined);
  await finish(page, "取消");
  await verifyMember(browser, true);
  await editPermissions(page, roles.find((item) => item.scope === "devices").name);
  stage = "role membership removal";
  for (const { path, name } of roles) {
    await go(page, path);
    await button(row(page, name), "成员").click();
    await check(panel, member.name).click();
    await button(panel, "移除成员").click();
    await check(panel, member.name).waitFor({ state: "hidden" });
    await finish(page, "关闭");
  }
  console.log("PASS  role assignment, effective control policy and membership removal");
}

async function audits(page) {
  for (const path of ["login_log", "console-audit", "audit_conn", "audit_file", "audit_alarm"]) {
    stage = "filtered export of " + path;
    await go(page, path);
    await button(page, "过去 7 天").click();
    const [csv, request] = await Promise.all([
      page.waitForEvent("download"),
      page.waitForRequest((req) => new URL(req.url()).pathname === "/api/admin/" + path + "/export"),
      button(page, "导出 CSV").click(),
    ]);
    const query = new URL(request.url()).searchParams;
    assert.ok(query.get("from") && query.get("to") && !query.has("page"));
    const bytes = [];
    for await (const chunk of await csv.createReadStream()) bytes.push(chunk);
    const lines = Buffer.concat(bytes).toString("utf8").trim().split(/\r?\n/);
    assert.ok(lines[0].includes("created_at_utc"));
    if (path === "console-audit" || path === "login_log") assert.ok(lines.length > 1);
    await csv.delete();
    if (path === "console-audit" || path === "login_log") {
      const [download, selected] = await Promise.all([
        page.waitForEvent("download"),
        page.waitForRequest((req) => new URL(req.url()).pathname === "/api/admin/" + path + "/export"),
        page.getByRole("button", { name: /^导出本页/ }).click(),
      ]);
      const params = new URL(selected.url()).searchParams;
      assert.ok(params.get("ids"));
      for (const key of ["from", "to"]) assert.equal(params.get(key), query.get(key));
      const contents = [];
      for await (const chunk of await download.createReadStream()) contents.push(chunk);
      const ids = Buffer.concat(contents).toString("utf8").trim().split(/\r?\n/).slice(1)
        .map((line) => /^"?(\d+)"?,/.exec(line)?.[1]);
      assert.deepEqual(ids, params.get("ids").split(","));
      assert.ok(download.suggestedFilename().endsWith("-page-1.csv"));
      await download.delete();
    }
  }
  console.log("PASS  five date-filtered CSV exports and exact current-page login and management logs");
}

async function managedSettings(page) {
  stage = "Compose defaults and browser override";
  await go(page, "webclient-settings");
  const server = page.getByRole("radio", { name: "服务端持久配置", exact: true });
  const local = page.getByRole("radio", { name: "浏览器本地覆盖", exact: true });
  const api = page.getByRole("textbox", { name: "API 服务器", exact: true });
  await page.getByText("部署托管", { exact: true }).first().waitFor();
  assert.equal(await page.getByText("部署托管", { exact: true }).count(), 6);
  assert.ok(!await api.isEditable() && await button(page, "持久化到服务端").isDisabled());
  const initial = await api.inputValue();
  await local.click();
  await api.fill("https://qa.example.test");
  await button(page, "写入本地覆盖").click();
  await server.click();
  assert.equal(await api.inputValue(), initial);
  await local.click();
  assert.equal(await api.inputValue(), "https://qa.example.test");
  await button(page, "重置本地覆盖").click();
  assert.equal(await api.inputValue(), initial);
  console.log("PASS  managed settings and isolated browser override");
}

async function invite(page) {
  stage = "SMTP and invitation";
  const panel = dialog(page);
  const name = randomName(), email = name + "@example.test";
  await go(page, "users");
  await button(page, "邀请用户").click();
  await panel.getByRole("link", { name: "配置 SMTP" }).click();
  await field(page, "配置名称").fill("QA mail");
  await field(page, "SMTP 主机").fill("lumapier-qa-mail");
  await field(page, "SMTP 端口").fill("1025");
  await page.locator("label").filter({ hasText: "TLS 模式" }).locator("select").selectOption("none");
  await field(page, "发件地址").fill("admin@example.test");
  await field(page, "发件人名称").fill("QA");
  const [response] = await Promise.all([
    page.waitForResponse((r) => new URL(r.url()).pathname === "/api/admin/config/smtp" && r.request().method() === "POST"),
    button(page, "保存 SMTP 配置").click(),
  ]);
  await page.getByText("SMTP 配置已保存", { exact: true }).waitFor();
  const saved = (await response.json()).data;
  assert.ok(saved.host === "lumapier-qa-mail" && Number(saved.port) === 1025);
  await field(page, "SMTP 端口").fill("1026");
  assert.ok(await button(page, "发送测试邮件").isDisabled());
  if (!saved.enabled) assert.ok(await button(page, "启用此配置").isDisabled());
  await field(page, "SMTP 端口").fill("1025");
  assert.ok(await button(page, "发送测试邮件").isEnabled());
  if (!saved.enabled) {
    await button(page, "启用此配置").click();
    await page.getByText("SMTP 配置已启用", { exact: true }).waitFor();
  }
  await go(page, "users");
  await button(page, "邀请用户").click();
  await panel.locator('input[name="name"]').fill(name);
  await panel.locator('input[name="email"]').fill(email);
  await panel.locator("select").selectOption(team);
  await finish(page, "发送邀请");
  await row(page, name).getByText(team, { exact: true }).waitFor();
  if (mailpit) {
    const url = "http://127.0.0.1:38025/api/v1/search?query=" + encodeURIComponent("to:" + email);
    let delivered = false;
    for (let count = 0; count < 10 && !delivered; count++) {
      if (count) await wait(250);
      const result = await getJson(url);
      delivered = result.messages.some((item) => item.To.some((to) => to.Address === email));
    }
    assert.ok(delivered);
  }
  console.log("PASS  invitation through isolated SMTP");
}

let browser;
try {
  const status = await getJson(origin + "/api/admin/setup/status");
  assert.ok(status.code === 0 && status.data.initialized === false && status.data.can_initialize === true);
  stage = "start Chromium";
  browser = await chromium.launch({ headless: true, executablePath: chrome });
  const page = await newPage(browser);
  await initialize(page);
  await verifyOverview(page);
  if (process.env.LUMAPIER_QA_BACKUP_BYTES) {
    await verifyBackup(page, process.env.LUMAPIER_QA_BACKUP_BYTES);
    await verifyStorage(page);
    await managedSettings(page);
  }
  await grants(page);
  await verifyMember(browser, false);
  await roles(browser, page);
  await audits(page);
  if (!skipMail) await invite(page);
  else console.log("SKIP  isolated SMTP and invitation");
  stage = "logout and browser health";
  await button(page, "退出登录").click();
  await page.waitForURL("**/#/login");
  assert.equal(errors, 0);
  console.log("PASS  Console browser smoke");
} catch (error) {
  // Playwright errors can contain field values, URLs and rendered text.
  const line = /run\.mjs:(\d+):/.exec(error.stack ?? "")?.[1] ?? "?";
  console.error(`FAIL  ${stage} (line ${line})`);
  process.exitCode = 1;
} finally {
  await browser?.close();
}
