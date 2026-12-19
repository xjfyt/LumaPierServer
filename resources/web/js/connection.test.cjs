const assert = require("node:assert/strict");
const test = require("node:test");
const { runInNewContext } = require("node:vm");
const { build } = require("vite");

async function loadClient(entry = "connection", globals = { isDesktop: () => true }, env = {}) {
  const [bundle] = await build({
    configFile: false,
    logLevel: "error",
    build: {
      write: false,
      minify: false,
      lib: { entry: `src/${entry}.ts`, name: "Client", formats: ["iife"] },
      rollupOptions: {
        external: ["./globals", "./connection"],
        output: { globals: () => entry === "guest-viewer" ? "Connection" : "globals" },
      },
    },
  });
  const context = { location: new URL("http://localhost/webclient/"), globals, crypto,
    performance, AbortController, setTimeout, clearTimeout, ...env };
  runInNewContext(bundle.output[0].code, context);
  return context;
}

test("Legacy desktop input sends shifted letters as text and preserves shortcuts", async () => {
  const context = await loadClient();
  const connection = new context.Client();
  const sent = [];
  connection._ws = { sendMessage: ({ key_event }) => sent.push(key_event) };
  function key(name, { down = true, press = false, shift = false, ctrl = false, alt = false, meta = false } = {}) {
    connection.inputKey(name, down, press, alt, ctrl, shift, meta);
    return sent.shift();
  }

  const letter = (...args) => String.fromCharCode(key(...args).chr);
  assert.equal(letter("VK_A"), "a");
  assert.equal(letter("VK_B", { shift: true }), "B");
  assert.equal(letter("VK_B", { down: false }), "B");
  assert.equal(letter("VK_X", { shift: true, press: true, down: false }), "X");
  assert.equal(letter("VK_B"), "b");
  assert.equal(letter("VK_B", { down: false, shift: true }), "b");
  for (const modifier of ["ctrl", "alt", "meta"]) {
    const shortcut = key("VK_Z", { [modifier]: true, shift: true });
    assert.equal(String.fromCharCode(shortcut.chr), "z");
    assert.equal(shortcut.modifiers.length, 2);
  }
  assert.equal(key("VK_LEFT", { shift: true }).control_key, key("VK_LEFT").control_key);
  assert.equal(letter("b", { shift: true }), "b");
  context.globals.isDesktop = () => false;
  assert.equal(letter("VK_B", { shift: true }), "b");
});

test("Unsupported permission notices do not interrupt video or a subsequent disconnect", async () => {
  let closed = 0, draws = 0, reason;
  const context = await loadClient("connection", { draw: () => draws++ });
  const connection = new context.Client();
  const queue = [4, 5, 6, 7, 8, 99].map(permission => ({ misc: { permission_info: { permission, enabled: false } } }));
  queue.push({ misc: { close_reason: "Closed manually by web console" } });
  connection._ws = { next() { assert.ok(queue.length); return queue.shift(); }, close() { closed++; } };
  connection.setMsgbox((_, __, message) => reason = message);
  connection.draw({});
  await connection.msgLoop();
  assert.deepEqual([draws, closed, reason], [1, 1, "Closed manually by web console"]);
});

test("Login retries preserve a nonzero, exactly encoded session ID", async () => {
  const { Client } = await loadClient();
  const { LoginRequest } = (await loadClient("message")).Client;
  const connection = new Client();
  const ids = [];
  connection._options = {};
  connection._ws = { sendMessage({ login_request }) {
    const wire = LoginRequest.encode(login_request).finish();
    ids.push(LoginRequest.decode(wire).session_id);
  } };
  connection.login();
  connection.login();
  assert.ok(Number.isSafeInteger(ids[0]) && ids[0] > 0);
  assert.equal(ids[0], ids[1]);
  assert.equal(LoginRequest.decode(new Uint8Array()).session_id, 0);
});

const tick = () => new Promise(resolve => setImmediate(resolve));
const video = { vp9s: { frames: [{ data: new Uint8Array([1]), key: true }] } };

test("VP9 cold start buffers one batch, requests a refresh after overflow and releases on close", async () => {
  const sent = [], drawn = [];
  let ready, closed = 0;
  const decoder = {
    init(callback) { ready = callback; },
    processFrame(_, callback) { callback(true); },
    frameBuffer: "first",
    close() { closed++; },
  };
  const window = { OGVLoader: { loadClass: (_, cb) => cb(async () => decoder) } };
  const { Client } = await loadClient("connection", { msgbox() {} }, { window });
  const connection = new Client();
  connection._ws = { sendMessage: ({ misc }) => sent.push(misc), close() {} };
  connection.setDraw((frame, time) => drawn.push([frame, time]));
  const loading = connection.loadVideoDecoder();
  connection.handleVideoFrame(video, 17);
  connection.handleVideoFrame(video, 18);
  await tick();
  assert.deepEqual(drawn, []);
  ready();
  await loading;
  assert.deepEqual(drawn, [["first", 17]]);
  assert.equal(sent.filter(m => m.video_received).length, 2);
  assert.equal(sent.filter(m => m.refresh_video).length, 1);
  connection.close();
  connection.close();
  assert.equal(closed, 1);
});

test("Display changes and disconnect discard late VP9 init and decode results", async () => {
  const drawn = [], closed = [], sent = [], workers = [];
  const window = { OGVLoader: { loadClass(_, cb) {
    const worker = {
      frameBuffer: workers.length,
      init(ready) { this.ready = ready; },
      processFrame(_, done) { this.done = done; },
      close() { closed.push(this.frameBuffer); },
    };
    workers.push(worker);
    cb(async () => worker);
  } } };
  const { Client } = await loadClient("connection", { msgbox() {}, pushEvent() {} }, { window });
  const connection = new Client();
  connection._ws = { sendMessage: ({ misc }) => sent.push(misc), close() {} };
  connection.setDraw(frame => drawn.push(frame));
  const switchTo = async display => {
    connection.handleMisc({ switch_display: { display } });
    connection.handleVideoFrame(video);
    await tick();
  };
  await switchTo(0);
  workers[0].ready();
  await tick();
  await switchTo(1);
  await switchTo(0);
  workers[2].ready();
  workers[1].ready();
  await tick();
  workers[0].done(true);
  workers[2].done(true);
  connection.handleVideoFrame(video);
  connection.close();
  workers[2].done(true);
  assert.deepEqual(closed, [0, 1, 2]);
  assert.deepEqual(drawn, [2]);
  assert.equal(sent.length, 1);
});

test("Closing during VP9 factory setup frees the late worker without decoding", async () => {
  let finish, released = 0;
  const window = { OGVLoader: { loadClass: (_, cb) => cb(() => new Promise(resolve => finish = resolve)) } };
  const { Client } = await loadClient("connection", {}, { window });
  const connection = new Client();
  const pending = connection.loadVideoDecoder();
  connection.handleVideoFrame(video);
  await tick();
  connection.close();
  finish({ close() { released++; } });
  await pending;
  assert.equal(released, 1);
});

test("A stalled decoder reports a single failure and releases the worker", async () => {
  let timeout, released = 0, reason;
  const window = { OGVLoader: { loadClass: (_, cb) => cb(async () => ({
    init() {}, close() { released++; },
  })) } };
  const { Client } = await loadClient("connection", {}, {
    window, setTimeout(callback) { timeout = callback; },
  });
  const connection = new Client();
  connection.setMsgbox((_, __, text) => reason = text);
  connection.loadVideoDecoder();
  await tick();
  timeout();
  connection.close();
  assert.equal(reason, "Video decoder unavailable");
  assert.equal(released, 1);
});

test("Web and guest viewers enable input only after drawing the selected display", async () => {
  for (const path of ["/webclient/viewer.html", "/webguest/"]) {
    const nodes = new Map(), draws = [], keys = [];
    const node = id => {
      if (!nodes.has(id)) nodes.set(id, {
        dataset: {}, focus() {}, querySelector: node, querySelectorAll: () => [],
        addEventListener(name, handler) { this[name] = handler; },
        replaceChildren() {},
      });
      return nodes.get(id);
    };
    let draw, clock = 10, timeout, refreshes = 0, resets = 0;
    class Connection {
      setMsgbox() {}
      setDraw(fn) { draw = fn; }
      start() {}
      inputKey(name, down) { if (down) keys.push(name); }
      switchDisplay() {}
      refresh() { refreshes++; }
      loadVideoDecoder() { resets++; }
      close() {}
    }
    const window = {
      YUVCanvas: { attach: () => ({ drawFrame: frame => draws.push(frame) }) },
      addEventListener() {}, clearTimeout() { timeout = undefined; }, setTimeout(fn) { timeout = fn; },
    };
    await loadClient("guest-viewer", {}, {
      Connection, window, location: new URL("http://localhost" + path),
      document: { documentElement: { style: {} }, getElementById: node, addEventListener() {} },
      navigator: { language: "zh" }, Option: class {}, matchMedia: () => ({}),
      sessionStorage: { removeItem() {}, getItem: () => JSON.stringify({ owner: "test", id: "test", peer_id: "test" }) },
      localStorage: { getItem: key => key === "lumapier.web.session"
        ? JSON.stringify({ owner: "test", token: "test" }) : null, setItem() {} },
      performance: { now: () => clock },
    });
    const emit = (name, payload) => window.onGlobalEvent(JSON.stringify({ name, ...payload }));
    const press = () => node("#guest-canvas").keydown({ key: "a", preventDefault() {} });
    emit("peer_info", { displays: "[{},{}]", current_display: "0" });
    press();
    assert.match(node("#guest-status").textContent, /等待首帧/);
    clock = 42;
    draw("A", 30);
    assert.equal(node("#guest-timing").textContent, "等待视频 20 ms · 收帧到绘制 12 ms");
    assert.equal(node("#guest-status").textContent, "已连接");
    press();
    node("#guest-display").value = "1";
    node("#guest-display").change();
    draw("stale", 45);
    press();
    // The device can silently ignore an invalid display request.
    timeout();
    assert.equal(node("#guest-display").value, "0");
    assert.deepEqual([refreshes, resets], [1, 1]);
    press();
    assert.deepEqual(keys, ["a"]);
    draw("A refreshed", 46);
    assert.equal(node("#guest-status").textContent, "已连接");
    press();
    node("#guest-display").value = "1";
    node("#guest-display").change();
    emit("switch_display", { display: "1" });
    emit("permission", { keyboard: "false" });
    draw("B", 48);
    assert.equal(node("#guest-status").textContent, "仅查看");
    press();
    node("#guest-disconnect").click();
    draw("closed", 51);
    assert.deepEqual(draws, ["A", "A refreshed", "B"]);
    assert.deepEqual(keys, ["a", "a"]);
  }
});
