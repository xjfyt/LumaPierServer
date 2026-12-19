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
          this._ws = { sendMessage() {}, close() {} };
          this.loadVideoDecoder();
          window.onGlobalEvent(JSON.stringify({ name: "peer_info", displays: "[{}]", current_display: "0" }));
        };
      `;
    },
  }],
  build: { write: false, lib: { entry: join(root, "src/main.ts"), name: "Viewer", formats: ["iife"] } },
});
const code = bundle.output.find(file => file.type === "chunk").code;

function setup(mode) {
  sessionStorage.setItem("rustdesk-console.guest", JSON.stringify({ peer_id: "sample" }));
  sessionStorage.setItem("lumapier.connect", JSON.stringify({ id: "sample", owner: "sample" }));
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
  const samples = delays.slice(1).sort((a, b) => a - b);
  const percentile = n => samples[Math.floor(samples.length * n)].toFixed(1);
  return { acks, native, drawn: delays.length, refreshes, validPixels, width: canvas.width, height: canvas.height,
    firstMs: delays[0].toFixed(1), medianMs: percentile(0.50), p95Ms: percentile(0.95) };
}

async function run(browser, path, mode) {
  const guest = path === "/webguest/";
  const base = guest ? path : "/webclient/";
  const count = ["native", "wasm"].includes(mode) ? 61 : 4;
  const errors = [], assets = [];
  const page = await browser.newPage({ serviceWorkers: "block", viewport: guest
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
  await page.goto("http://localhost" + path);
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
  console.log({ path, mode, ...result, deltas: frames.deltas, taskMs, fallbackFiles: assets.length });
  assert.deepEqual([result.acks, result.drawn, result.refreshes], [count, count, 0]);
  assert.deepEqual([result.width, result.height], [1280, 720]);
  assert(result.validPixels);
  assert.equal(result.native, mode === "native" ? count : mode === "late" ? 1 : 0);
  assert.equal(assets.length > 0, mode !== "native");
  await page.locator("#guest-disconnect").click();
  assert(await page.locator("#guest-canvas").isHidden());
  assert.deepEqual(errors, []);
  await page.close();
}

const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROME_BIN });
try {
  console.log("Chromium", browser.version());
  for (const path of ["/webguest/", "/webclient/viewer.html"]) {
    for (const mode of ["native", "wasm", "early", "late", "stall"]) await run(browser, path, mode);
  }
} finally {
  await browser.close();
}
