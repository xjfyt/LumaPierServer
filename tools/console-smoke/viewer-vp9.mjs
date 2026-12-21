// Run from the server root. No service, login, saved profile or live device is used.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { chromium } from "playwright-core";

assert(process.argv[2] && process.env.CHROME_BIN, "Set CHROME_BIN and pass the isolated Web Client build directory");
const root = resolve(process.argv[2]);
const web = resolve("resources/web");
const { build } = createRequire(join(root, "package.json"))("vite");
const html = await readFile(join(web, "guest.html"), "utf8");
// Inject the local source of frames only in this in-memory build.
const [bundle] = await build({
  root, configFile: false, logLevel: "error",
  plugins: [{
    name: "synthetic-viewer",
    enforce: "pre",
    transform(source, id) {
      if (!id.endsWith("/src/connection.ts")) return;
      return source + `
        Connection.prototype.start = async function () {
          window.viewer = this;
          window.sent = [];
          window.videoOptions = [];
          window.buttons = [];
          this._options = {};
          this._ws = { close() {}, sendMessage(payload) {
            const wire = message.Message.encode(message.Message.fromPartial(payload)).finish();
            const { key_event: k, mouse_event: m, misc } = message.Message.decode(wire);
            if (misc?.option) window.videoOptions.push([misc.option.image_quality, misc.option.custom_fps]);
            if (misc?.refresh_video) window.videoOptions.push("refresh");
            if (m && m.mask) window.buttons.push([m.mask, m.x, m.y]);
            if (m && (m.mask || location.hash === "#watch")) window.sent.push(m.mask);
            if (k) window.sent.push(k.seq || [k.down, k.chr || k.unicode || message.ControlKey[k.control_key]]);
          } };
          this.loadVideoDecoder();
          const screen = { name: "", x: 0, y: 0, width: 1280, height: 720 };
          this._peerInfo = { displays: [screen, { ...screen, x: -1280 }], current_display: 0 };
          globals.pushEvent("peer_info", this._peerInfo);
          window.sync = displays => {
            const wire = message.Message.encode(message.Message.fromPartial({ peer_info: { displays } })).finish();
            this.syncDisplays(message.Message.decode(wire).peer_info);
          };
        };
      `;
    },
  }],
  build: { write: false, lib: { entry: join(root, "src/main.ts"), name: "Viewer", formats: ["iife"] } },
});
const code = bundle.output.find(file => file.type === "chunk").code;

function setup(mode) {
  sessionStorage.setItem("rustdesk-console.guest", JSON.stringify({ peer_id: "sample" }));
  const watch = location.hash === "#watch";
  sessionStorage.setItem(watch ? "lumapier.connect.watch" : "lumapier.connect",
    JSON.stringify({ id: "sample", owner: "sample", issuedAt: Date.now(), viewOnly: watch || undefined, lang: "zh" }));
  localStorage.setItem("lumapier.web.session", JSON.stringify({ owner: "sample", token: "sample" }));
  if (mode === "wasm") window.VideoDecoder = undefined;
  if (mode === "wasm" || mode === "native") return;
  const decode = VideoDecoder.prototype.decode;
  let count = 0;
  VideoDecoder.prototype.decode = function (packet) {
    if (mode === "stall") return;
    if (++count === (mode === "late" ? 2 : 1)) throw new Error("Simulated native decoder failure");
    return decode.call(this, packet);
  };
}

async function encode({ count, mode }) {
  const canvas = document.createElement("canvas");
  canvas.width = 1280;
  canvas.height = 720;
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#1653cc";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  const packets = window.packets = [];
  const encoder = new VideoEncoder({
    output(chunk) {
      const data = new Uint8Array(chunk.byteLength);
      chunk.copyTo(data);
      packets.push({ data, key: chunk.type === "key", pts: 0 });
    },
    error(error) { throw error; },
  });
  encoder.configure({ codec: "vp09.00.31.08", width: 1280, height: 720, latencyMode: "realtime",
    framerate: 30, bitrate: 3000000 });
  for (let i = 0; i < count; i++) {
    ctx.fillStyle = "#00bb33";
    ctx.fillRect(110 + i * 15, 80 + i * 8, 70, 70);
    const frame = new VideoFrame(canvas, { timestamp: i * 33333 });
    encoder.encode(frame, { keyFrame: i % 30 === 0 || (i === 1 && mode === "late") });
    frame.close();
    await encoder.flush();
  }
  encoder.close();
  return { count: packets.length, deltas: packets.filter(p => !p.key).length };
}

async function play() {
  const client = window.viewer;
  const canvas = document.getElementById("guest-canvas");
  const draw = client.draw.bind(client);
  const sendMessage = client._ws.sendMessage;
  const delays = [];
  let native = 0, acks = 0, refreshes = 0, validPixels = true;
  client.draw = (image, receivedAt) => {
    draw(image, receivedAt);
    delays.push(performance.now() - receivedAt);
    if (image.nativeFrame) native++;
    if (delays.length === 1 || delays.length === window.packets.length) {
      const ctx = document.createElement("canvas").getContext("2d");
      ctx.drawImage(canvas, 20, 20, 1, 1, 0, 0, 1, 1);
      const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data;
      validPixels &&= !canvas.hidden && r < 80 && g > 40 && b > 135 && a === 255;
      // Sample the leading edge of the moving rectangle, not the previous frame.
      const i = delays.length - 1;
      ctx.drawImage(canvas, 170 + i * 15, 140 + i * 8, 1, 1, 0, 0, 1, 1);
      validPixels &&= ctx.getImageData(0, 0, 1, 1).data[1] > 110;
    }
  };
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("Missing frame acknowledgement")), 20000);
    const send = () => client.handleVideoFrame({ vp9s: { frames: [window.packets[acks]] } });
    client._ws.sendMessage = ({ misc }) => {
      if (misc?.refresh_video) refreshes++;
      if (!misc?.video_received) return;
      if (++acks < window.packets.length) return queueMicrotask(send);
      clearTimeout(timer);
      resolve();
    };
    send();
  });
  client.draw = draw;
  client._ws.sendMessage = sendMessage;
  const samples = delays.slice(1).sort((a, b) => a - b);
  const percentile = n => samples[Math.floor(samples.length * n)].toFixed(1);
  return { acks, native, drawn: delays.length, refreshes, validPixels, width: canvas.width, height: canvas.height,
    firstMs: delays[0].toFixed(1), medianMs: percentile(0.50), p95Ms: percentile(0.95) };
}

async function checkInput(page, mobile) {
  const sent = () => page.evaluate(() => window.sent.splice(0));
  const permit = enabled => page.evaluate(enabled =>
    window.viewer.handleMisc({ permission_info: { permission: 0, enabled } }), enabled);
  const canvas = page.locator("#guest-canvas");
  const display = page.locator("#guest-display");
  const rect = await canvas.boundingBox();
  const x = Math.floor(rect.x + rect.width / 2), y = Math.floor(rect.y + rect.height / 2);
  await canvas.focus();
  await page.keyboard.down("Shift");
  await page.keyboard.down("KeyA");
  await page.keyboard.up("Shift");
  await page.keyboard.up("KeyA");
  await display.focus();
  assert.deepEqual(await sent(), [[true, "Shift"], [true, 65], [false, "Shift"], [false, 65]]);
  await canvas.focus();
  await page.keyboard.down("k");
  await permit(false);
  await page.keyboard.up("k");
  await display.focus();
  await page.mouse.click(x, y);
  assert.deepEqual(await sent(), [[true, 107]]);
  await permit(true);
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 30, y + 10, { steps: 3 });
  await display.selectOption({ value: "1" });
  await page.mouse.up();
  assert(await canvas.isHidden());
  assert.deepEqual(await sent(), [9, 10]);
  await page.evaluate(() => {
    window.viewer.handleMisc({ switch_display: { display: 1, x: -1280, y: 0, width: 1280, height: 720 } });
    window.viewer.handleVideoFrame({ vp9s: { frames: [window.packets[0]] } });
  });
  await canvas.waitFor();
  if (!mobile) return;
  await page.touchscreen.tap(x, y);
  assert.deepEqual(await sent(), [9, 10]);
  const field = page.locator("#guest-text-input");
  const session = await page.context().newCDPSession(page);
  await field.focus();
  await session.send("Input.imeSetComposition", { text: "暂", selectionStart: 1, selectionEnd: 1 });
  await permit(false);
  assert.equal(await field.inputValue(), "");
  await permit(true);
  await field.focus();
  await page.keyboard.insertText("后");
  await page.keyboard.press("Backspace");
  assert.deepEqual(await sent(), ["后", [true, "Backspace"], [false, "Backspace"]]);
}

async function checkWatch(page, mobile) {
  const canvas = page.locator("#guest-canvas");
  assert.equal(await page.evaluate(() => sessionStorage.getItem("lumapier.connect.watch")), null);
  for (const enabled of [false, true]) {
    await page.evaluate(enabled => {
      for (const permission of [0, 2]) window.viewer.handleMisc({ permission_info: { permission, enabled } });
    }, enabled);
    assert.equal(await page.locator("#guest-status").textContent(), "仅查看");
    assert(await page.locator("#guest-ime").isHidden());
    assert(await page.locator("#guest-text-input").isHidden());
    await canvas.focus();
    await page.keyboard.press("a");
    await canvas.click();
    await page.mouse.wheel(0, 100);
    if (mobile) await canvas.tap();
    await canvas.evaluate(element => {
      const clipboardData = new DataTransfer();
      clipboardData.setData("text/plain", "示例");
      element.dispatchEvent(new ClipboardEvent("paste", { clipboardData }));
      const field = document.getElementById("guest-text-input");
      field.dispatchEvent(new CompositionEvent("compositionend", { data: "示例" }));
      field.dispatchEvent(new InputEvent("input", { data: "示例" }));
    });
  }
  await page.locator("#guest-display").selectOption({ value: "1" });
  await page.evaluate(() => {
    window.viewer.handleMisc({ switch_display: { display: 1, x: -1280, y: 0, width: 1280, height: 720 } });
    window.viewer.handleVideoFrame({ vp9s: { frames: [window.packets[0]] } });
  });
  await canvas.waitFor();
  assert.equal(await page.locator("#guest-status").textContent(), "仅查看");
  await canvas.click();
  assert.deepEqual(await page.evaluate(() => window.sent), []);
}

async function checkVideoTools(page, mobile, watch) {
  const canvas = page.locator("#guest-canvas");
  const stage = page.locator(".guest-stage");
  const options = page.locator("#guest-options");
  const pan = page.locator("#guest-pan");
  const dialog = page.locator("#guest-video");
  const done = dialog.locator(".guest-video-title button");
  const assertLayout = async () => {
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    const rect = await canvas.boundingBox();
    assert(Math.abs(rect.width / rect.height - 16 / 9) < .01);
    return rect;
  };
  await page.setViewportSize(mobile ? { width: 360, height: 740 } : { width: 960, height: 600 });
  if (!mobile) {
    await page.locator("#guest-fullscreen").click();
    await page.waitForFunction(() => !!document.fullscreenElement);
  }
  const fit = await assertLayout();
  assert(fit.width <= (mobile ? 360 : 960));
  await options.click();
  assert(await dialog.isVisible());
  assert.equal(await page.locator("#guest-resolution").textContent(), "1280 × 720");
  await page.locator("#guest-quality").selectOption("low");
  await page.locator("#guest-rate").selectOption("15");
  await page.locator("#guest-quality").selectOption("best");
  await page.locator("#guest-rate").selectOption("60");
  await page.locator("#guest-zoom").selectOption("original");
  await page.locator("#guest-refresh").click();
  assert.deepEqual(await page.evaluate(() => window.videoOptions.splice(0)), [[2, 0], [0, 15], [4, 0], [0, 60], "refresh"]);
  assert.equal((await assertLayout()).width, 1280);
  assert.equal(await pan.isHidden(), watch);
  if (!watch) await pan.click();
  await page.evaluate(() => { window.sent.length = window.buttons.length = 0; });
  const box = await stage.boundingBox();
  const x = Math.round(box.x + box.width * .65), y = Math.round(box.y + box.height * .6);
  if (mobile) {
    const session = await page.context().newCDPSession(page);
    for (const [type, touchPoints] of [
      ["touchStart", [{ x, y }]], ["touchMove", [{ x: x - 50, y }]],
      ["touchMove", [{ x: x - 120, y }]], ["touchEnd", []],
    ]) await session.send("Input.dispatchTouchEvent", { type, touchPoints });
    await session.detach();
  } else {
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x - 120, y, { steps: 5 });
    await page.mouse.up();
  }
  // TouchEnd can start a compositor fling. Wait for the positive offset
  // to settle across animation frames before placing the next tap.
  await page.waitForFunction(() => {
    const offset = document.querySelector(".guest-stage").scrollLeft;
    window.stableFrames = offset > 0 && offset === window.panOffset ? window.stableFrames + 1 : 0;
    window.panOffset = offset;
    return window.stableFrames >= 6;
  }, null, { timeout: 5000 });
  assert.deepEqual(await page.evaluate(() => window.sent), []);
  if (!watch) {
    await pan.click();
    await stage.evaluate(el => el.scrollTo({ left: 180, top: 100, behavior: "instant" }));
    // Use the same event instant as the viewer. Playwright's earlier box
    // and a touch's layout viewport can differ during a mobile relayout.
    await canvas.evaluate(el => el.addEventListener("pointerdown", event => {
      const { left, top } = el.getBoundingClientRect();
      window.tap = { x: event.clientX - left, y: event.clientY - top, scrollLeft: el.parentElement.scrollLeft };
    }, { capture: true, once: true }));
    const stageRect = await stage.boundingBox();
    const px = Math.round(stageRect.x + 50), py = Math.round(stageRect.y + 60);
    if (mobile) await page.touchscreen.tap(px, py);
    else await page.mouse.click(px, py);
    const { buttons, tap } = await page.evaluate(() => ({ buttons: window.buttons.splice(0), tap: window.tap }));
    assert.deepEqual(buttons.map(b => b[0]), [9, 10]);
    assert.equal(tap.scrollLeft, 180);
    const context = JSON.stringify({ mobile, px, py, tap, buttons });
    assert(Math.abs(buttons[0][1] - (tap.x - 1280)) <= 1, context);
    assert(Math.abs(buttons[0][2] - tap.y) <= 1, context);
  }
  if (mobile) await page.setViewportSize({ width: 740, height: 360 });
  await options.click();
  await page.locator("#guest-zoom").selectOption("fit");
  await done.click();
  await assertLayout();
  assert(await pan.isHidden());
  if (!mobile) {
    await page.locator("#guest-fullscreen").click();
    await page.waitForFunction(() => !document.fullscreenElement);
  }
  await page.evaluate(() => {
    const displays = window.viewer._peerInfo.displays;
    window.sync([...displays, { ...displays[0], x: 1280 }]);
  });
  assert.equal(await page.locator("#guest-display").inputValue(), "1");
  assert.equal(await page.locator("#guest-display option").count(), 3);
  assert(await canvas.isVisible());
  await page.evaluate(() => window.sync([]));
  assert(await canvas.isHidden());
  assert(await options.isHidden());
  await page.evaluate(mobile => {
    const display = { x: 0, y: 0, width: 1280, height: 720 };
    window.sync([display]);
    // The host may already have fallen back to the only remaining screen.
    if (!mobile) window.viewer.handleMisc({ switch_display: { ...display, display: 0 } });
    window.viewer.handleVideoFrame({ display: 0, vp9s: { frames: [window.packets[0]] } });
  }, mobile);
  await canvas.waitFor();
  assert(await page.locator("#guest-display").isHidden());
  if (watch) assert.deepEqual(await page.evaluate(() => window.sent), []);
  await options.click();
  await page.waitForFunction(() => document.querySelector("#guest-rendered").textContent.includes("FPS"), null, { timeout: 3000 });
  assert(parseFloat(await page.locator("#guest-traffic").textContent()) > 0);
  assert(parseFloat(await page.locator("#guest-rendered").textContent()) > 0);
  await done.click();
}

async function run(browser, path, mode, mobile, watch = false) {
  const guest = path === "/webguest/";
  const base = guest ? path : "/webclient/";
  const count = ["native", "wasm"].includes(mode) ? 61 : 4;
  const errors = [], assets = [];
  const page = await browser.newPage({ serviceWorkers: "block", isMobile: mobile, hasTouch: mobile, viewport: mobile
    ? { width: 390, height: 844 } : { width: 1280, height: 800 } });
  page.on("pageerror", error => errors.push(error.message));
  await page.context().routeWebSocket("**/*", socket => { errors.push("Unexpected WebSocket"); return socket.close(); });
  await page.context().route("**/*", route => {
    const url = new URL(route.request().url());
    const file = url.pathname.slice(base.length);
    if (url.origin !== "http://localhost" || !url.pathname.startsWith(base) || !/^[\w./-]*$/.test(file) || file.includes("..")) {
      errors.push("Unexpected request");
      return route.abort();
    }
    if (url.pathname === path) return route.fulfill({ contentType: "text/html", body: html.replace("/webguest/", base) });
    if (file === "js/dist/index.js") return route.fulfill({ contentType: "text/javascript", body: code });
    if (/^(ogvjs-|yuv-canvas-)/.test(file)) assets.push(file);
    return route.fulfill({ path: join(web, file) });
  });
  await page.addInitScript(setup, mode);
  await page.goto("http://localhost" + path + (watch ? "#watch" : ""));
  await page.waitForFunction(() => window.viewer);
  const frames = await page.evaluate(encode, { count, mode });
  assert.equal(frames.count, count);
  assert(frames.deltas > 0);
  const metrics = await page.context().newCDPSession(page);
  await metrics.send("Performance.enable");
  const task = async () => (await metrics.send("Performance.getMetrics")).metrics.find(m => m.name === "TaskDuration").value;
  const before = await task();
  const result = await page.evaluate(play);
  const taskMs = ((await task() - before) * 1000).toFixed(1);
  assert.deepEqual([result.acks, result.drawn, result.refreshes], [count, count, 0]);
  assert.deepEqual([result.width, result.height], [1280, 720]);
  assert(result.validPixels);
  assert.equal(result.native, mode === "native" ? count : mode === "late" ? 1 : 0);
  assert.equal(assets.length > 0, mode !== "native");
  if (watch) await checkWatch(page, mobile);
  else if (count === 61) await checkInput(page, mobile);
  if (count === 61) await checkVideoTools(page, mobile, watch);
  await page.locator("#guest-disconnect").click();
  assert(await page.locator("#guest-canvas").isHidden());
  assert.deepEqual(errors, []);
  console.log({ path, mode, mobile, watch, ...result, deltas: frames.deltas, taskMs, fallbackFiles: assets.length });
  await page.close();
}

const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROME_BIN });
try {
  console.log("Chromium", browser.version());
  for (const mobile of [false, true]) await run(browser, "/webclient/viewer.html", "native", mobile, true);
  for (const path of ["/webguest/", "/webclient/viewer.html"]) {
    for (const mode of ["native", "wasm"]) {
      for (const mobile of [false, true]) await run(browser, path, mode, mobile);
    }
    for (const mode of ["early", "late", "stall"]) await run(browser, path, mode, path === "/webguest/");
  }
} finally {
  await browser.close();
}
