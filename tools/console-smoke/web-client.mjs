import assert from "node:assert/strict";
import { randomInt, randomUUID } from "node:crypto";

// Called only after the Console smoke has initialized an empty QA instance and granted its test group.
export async function verifyWebClient(admin, { origin, member, devices, go, button, dialog, finish, stage }) {
  assert.ok(process.env.LUMAPIER_CONSOLE_QA === "1" && /^http:\/\/127\.0\.0\.1:(21114|33114)$/.test(origin));
  assert.equal(new URL(admin.url()).origin, origin);
  stage("Web client synthetic device and group move");
  const id = String(randomInt(100_000_000, 1_000_000_000));
  const report = await fetch(origin + "/api/sysinfo", {
    method: "POST", redirect: "error", signal: AbortSignal.timeout(8000),
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ id, uuid: randomUUID(), hostname: "QA station", os: "Windows", version: "1.5.5" }),
  });
  assert.ok(report.ok && await report.text() === "SYSINFO_UPDATED");
  await go(admin, "peers");
  stage("card layout, remembered list and group selection");
  const layout = admin.getByRole("group", { name: "设备视图", exact: true });
  // The overview test returned from the watch wall to the list before navigating away.
  await layout.getByRole("button", { name: "列表", exact: true, pressed: true }).waitFor();
  await button(layout, "卡片").click();
  const card = admin.getByRole("listitem", { name: "QA station · " + id, exact: true });
  await card.getByRole("heading", { name: "QA station", exact: true }).waitFor();
  const selection = { name: new RegExp("^选择移组 .*" + id + "$") };
  await card.getByRole("checkbox", selection).check();
  await button(layout, "列表").click();
  await card.waitFor({ state: "hidden" });
  assert.ok(await admin.getByRole("checkbox", selection).isChecked());
  console.log("PASS  default cards, saved list layout and selection across layout changes");
  stage("Web client synthetic device and group move");
  await button(admin, "批量移组").click();
  const target = dialog(admin).getByRole("combobox");
  const option = target.locator("option").filter({ hasText: devices });
  await option.waitFor({ state: "attached" });
  await target.selectOption(await option.getAttribute("value"));
  await finish(admin, "确认移组（1 项）");

  stage("independent Web client, prefill and input validation");
  // An empty tab shares the Console's origin storage. Install guards before loading any application code.
  const [page] = await Promise.all([
    admin.context().waitForEvent("page", { timeout: 15_000 }),
    admin.evaluate(() => { window.open("about:blank", "_blank", "noopener"); }),
  ]);
  page.setDefaultTimeout(15_000);
  let errors = 0;
  const calls = new Set();
  const allowed = new Set(["POST /api/login", "POST /api/currentUser", "GET /api/peers", "POST /api/logout"]);
  page.on("pageerror", () => errors++);
  page.on("response", (r) => { if (r.status() >= 300) errors++; });
  await page.routeWebSocket(/.*/, (socket) => { errors++; return socket.close(); });
  await page.route("**/*", (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const call = request.method() + " " + url.pathname;
    const asset = request.method() === "GET" && (url.pathname === "/webclient/" || url.pathname.startsWith("/webclient/ui/"));
    if (url.origin !== origin || !(asset || allowed.has(call))) { errors++; return route.abort(); }
    if (!asset) calls.add(call);
    return route.fallback();
  });
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto(origin + "/webclient/#/" + id);
  assert.equal(await page.locator('head meta[name="lumapier-watch"]').getAttribute("content"), "1");
  const signedOut = page.getByText("登录后查看设备", { exact: true });
  await signedOut.waitFor();
  const input = page.getByLabel("远程 ID", { exact: true });
  assert.ok(await input.inputValue() === id);
  await input.fill("not a valid id!");
  await input.press("Enter");
  await page.getByRole("alert").filter({ hasText: "请填写有效的设备 ID" }).waitFor();
  assert.equal(await input.getAttribute("aria-invalid"), "true");
  await button(page, "清空输入").click();
  assert.ok(await input.evaluate((el) => !el.value && document.activeElement === el));
  assert.equal(calls.size, 0);

  stage("Web client sign in, directory and dark mobile view");
  await button(page, "登录").click();
  const login = page.getByRole("dialog");
  await login.getByLabel("用户名").fill(member.name);
  await login.getByLabel("密码").fill(member.password);
  await button(login, "登录").click();
  const tile = page.getByRole("button", { name: /QA station/ });
  await tile.waitFor();
  assert.ok((await tile.innerText()).replaceAll(" ", "").includes(id));
  await button(page, "切换到深色").click();
  await page.setViewportSize({ width: 390, height: 844 });
  await button(page, "列表视图").click();
  assert.equal(await button(page, "列表视图").getAttribute("aria-pressed"), "true");
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 2));
  await page.reload();
  await tile.waitFor();
  await button(page, "最近连接").click();
  await page.getByText("暂无连接记录", { exact: true }).waitFor();
  assert.equal(await page.locator("html").getAttribute("data-theme"), "dark");
  await button(page, "设备列表").click();
  await tile.waitFor();

  stage("reciprocal revocation");
  return async () => {
    stage("Web client grant refresh and isolated sign out");
    await button(page, "刷新").click();
    await page.getByText("暂时没有可用设备", { exact: true }).waitFor();
    assert.equal(await tile.count(), 0);
    await button(page, "退出登录").click();
    await signedOut.waitFor();
    await page.reload();
    await signedOut.waitFor();
    assert.deepEqual(calls, allowed);
    assert.equal(errors, 0);
    await page.close();
    console.log("PASS  Web client prefill, independent login, directory, mobile dark mode, revocation and logout without remote sessions");
  };
}
