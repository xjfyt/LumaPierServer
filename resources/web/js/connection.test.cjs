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

test("Viewer consumes a fresh handoff once for the same account, separate from guest links", async () => {
  const now = Date.now();
  const launches = new Map();
  const env = {
    location: new URL("http://localhost/webclient/viewer.html"),
    sessionStorage: { getItem: key => launches.get(key), removeItem: key => launches.delete(key) },
    localStorage: { getItem: key => key === "lumapier.web.session" ?
      JSON.stringify({ owner: "a", token: "fixture" }) : null },
  };
  for (const overrides of [{ issuedAt: undefined }, { issuedAt: now - 30000 },
    { issuedAt: now + 60000 }, { owner: "b" }, { id: "/path" }]) {
    launches.set("lumapier.connect", JSON.stringify({ id: "desk", owner: "a", issuedAt: now, ...overrides }));
    assert.equal((await loadClient("guest", {}, env)).Client.webLaunch, undefined);
    assert.equal(launches.size, 0);
  }
  launches.set("lumapier.connect", JSON.stringify({ id: "desk", owner: "a", issuedAt: now }));
  launches.set("rustdesk-console.guest", JSON.stringify({ peer_id: "guest" }));
  const guest = (await loadClient("guest", {}, { ...env, location: new URL("http://localhost/webguest/") })).Client;
  assert.equal(guest.webLaunch, undefined);
  assert.equal(guest.guestLaunch.peer_id, "guest");
  assert.equal((await loadClient("guest", {}, env)).Client.webLaunch.id, "desk");
  assert.equal((await loadClient("guest", {}, env)).Client.webLaunch, undefined);
});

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
const delta = { vp9s: { frames: [{ data: new Uint8Array([2]), key: false }] } };

async function viewerDecoder(path = "/webguest/") {
  const instances = [], timers = new Map(), drawn = [], sent = [], wasm = [];
  const window = {
    VideoDecoder: class {
      constructor(callbacks) {
        this.callbacks = callbacks;
        this.chunks = [];
        this.closed = 0;
        instances.push(this);
      }
      configure(config) { this.config = config; }
      decode(chunk) { this.chunks.push(chunk); }
      emit(index) {
        let released = 0;
        this.callbacks.output({ timestamp: this.chunks[index].timestamp, close() { released++; } });
        assert.equal(released, 1);
      }
      close() { this.closed++; }
    },
    EncodedVideoChunk: class { constructor(init) { Object.assign(this, init); } },
    OGVLoader: { loadClass(_, resolve) {
      resolve(async () => ({
        init(ready) { ready(); },
        processFrame(buffer, done) { wasm.push(new Uint8Array(buffer)[0]); done(true); },
        frameBuffer: "wasm",
        close() {},
      }));
    } },
    YUVCanvas: {},
  };
  const { Client } = await loadClient("connection", { msgbox() {}, pushEvent() {} }, {
    window, location: new URL("http://localhost" + path),
    setTimeout(callback, ms) { timers.set(callback, ms); return callback; },
    clearTimeout(callback) { timers.delete(callback); },
  });
  const client = new Client();
  client._ws = { sendMessage: ({ misc }) => sent.push(misc), close() {} };
  client.setDraw((image, time) => drawn.push([image.nativeFrame?.timestamp ?? image, time]));
  await client.loadVideoDecoder();
  const counts = () => [sent.filter(m => m.video_received).length, sent.filter(m => m.refresh_video).length];
  return { client, instances, drawn, timers, counts, wasm };
}

test("Native VP9 decodes each packet in order, draws only the final output and frees stale frames", async () => {
  for (const path of ["/webguest/", "/webclient/viewer.html"]) {
    const { client, instances, drawn, timers, counts, wasm } = await viewerDecoder(path);
    const [first] = instances;
    assert.equal(first.config.optimizeForLatency, true);
    client.handleVideoFrame({ vp9s: { frames: [...video.vp9s.frames, ...delta.vp9s.frames] } }, 12);
    client.handleVideoFrame(delta, 13);
    assert.deepEqual(first.chunks.map(c => c.type), ["key", "delta"]);
    assert.equal(first.chunks[0].data, video.vp9s.frames[0].data);
    first.emit(0);
    assert.deepEqual(drawn, []);
    first.emit(1);
    assert.equal(first.chunks.length, 3);
    client.handleMisc({ switch_display: { display: 1 } });
    first.emit(2);
    first.callbacks.error();
    const second = instances[1];
    client.handleVideoFrame(video, 16);
    second.emit(0);
    client.handleVideoFrame(delta);
    client.close();
    second.emit(1);
    assert.deepEqual(drawn, [[2, 12], [1, 16]]);
    assert.deepEqual(counts(), [2, 0]);
    assert.deepEqual(wasm, []);
    assert.deepEqual(instances.map(d => d.closed), [1, 1]);
    assert.equal(timers.size, 0);
  }
});

test("A stalled native decoder replays its pending keyframe and dependent packets once in WASM", async () => {
  const { client, instances: [decoder], drawn, timers, counts, wasm } = await viewerDecoder();
  client.handleVideoFrame(video, 17);
  client.handleVideoFrame(delta, 19);
  const [[timeout, ms]] = timers;
  assert.equal(ms, 2000);
  timeout();
  decoder.emit(0);
  decoder.callbacks.error();
  await tick();
  assert.deepEqual(wasm, [1, 2]);
  assert.deepEqual(drawn, [["wasm", 17], ["wasm", 19]]);
  assert.deepEqual(counts(), [2, 0]);
  assert.equal(decoder.closed, 1);
  assert.equal(timers.size, 0);
  client.close();
});

test("Mid-stream native failure waits for a new keyframe before resuming in WASM", async () => {
  const { client, instances: [decoder], drawn, counts, wasm } = await viewerDecoder();
  client.handleVideoFrame(video, 1);
  decoder.emit(0);
  client.handleVideoFrame(delta, 2);
  decoder.callbacks.error();
  await tick();
  client.handleVideoFrame(delta, 3);
  assert.deepEqual(counts(), [3, 1]);
  assert.deepEqual(wasm, []);
  client.handleVideoFrame(video, 4);
  client.handleVideoFrame(delta, 5);
  assert.deepEqual(wasm, [1, 2]);
  assert.deepEqual(drawn, [[1, 1], ["wasm", 4], ["wasm", 5]]);
  assert.deepEqual(counts(), [5, 1]);
  client.close();
});

test("An asynchronous decoder failure between batches cannot reuse lost references", async () => {
  const { client, instances: [decoder], drawn, counts, wasm } = await viewerDecoder();
  client.handleVideoFrame(video, 1);
  decoder.emit(0);
  decoder.callbacks.error();
  await tick();
  assert.deepEqual(counts(), [1, 1]);
  client.handleVideoFrame(delta, 2);
  client.handleVideoFrame(video, 3);
  assert.deepEqual(wasm, [1]);
  assert.deepEqual(drawn, [[1, 1], ["wasm", 3]]);
  assert.deepEqual(counts(), [3, 1]);
  client.close();
});

test("A stalled viewer bounds the queue, acknowledges excess batches and refreshes once a slot opens", async () => {
  const { client, instances: [decoder], drawn, counts } = await viewerDecoder();
  client.handleVideoFrame(video, 1);
  for (let time = 2; time <= 50; time++) client.handleVideoFrame(delta, time);
  assert.equal(decoder.chunks.length, 1);
  assert.deepEqual(counts(), [46, 0]);
  for (let index = 0; index < 4; index++) decoder.emit(index);
  client.handleVideoFrame(delta, 51);
  assert.deepEqual(counts(), [51, 1]);
  assert.equal(decoder.chunks.length, 4);
  client.handleVideoFrame(video, 52);
  decoder.emit(4);
  assert.deepEqual(drawn.map(([, time]) => time), [1, 2, 3, 4, 52]);
  assert.deepEqual(counts(), [52, 1]);
  client.close();
});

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
        dataset: {}, style: { setProperty() {} }, focus() {}, querySelector: node, querySelectorAll: () => [],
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
      setInterval() {}, clearInterval() {},
      YUVCanvas: { attach: () => ({ drawFrame: frame => draws.push(frame) }) },
      addEventListener() {}, clearTimeout() { timeout = undefined; }, setTimeout(fn) { timeout = fn; },
    };
    await loadClient("guest-viewer", {}, {
      Connection, window, location: new URL("http://localhost" + path),
      document: { documentElement: { style: {} }, getElementById: node, addEventListener() {} },
      navigator: { language: "zh" }, Option: class {}, matchMedia: () => ({}),
      sessionStorage: { removeItem() {}, getItem: key => key === "lumapier.connect.watch" ? null : JSON.stringify({ owner: "test", id: "test", peer_id: "test", issuedAt: Date.now() }) },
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

async function inputViewer(path, touch = true) {
  const nodes = new Map(), timers = new Map(), sent = [], modifiers = [];
  const clock = { now: 0, reads: 0 }, captures = new Set(), transitions = [];
  let draw, id = 0;
  const node = key => {
    if (!nodes.has(key)) nodes.set(key, {
      dataset: {}, style: { setProperty() {} }, focus() { document.activeElement = this; }, replaceChildren() {},
      setPointerCapture(id) { captures.add(id); },
      hasPointerCapture(id) { return captures.has(id); },
      releasePointerCapture(id) { captures.delete(id); },
      querySelector: node, querySelectorAll: () => [],
      addEventListener(name, callback) { this[name] = callback; },
    });
    return nodes.get(key);
  };
  const window = Object.assign(node("window"), {
    setInterval() {}, clearInterval() {},
    YUVCanvas: { attach: () => ({ drawFrame() {} }) },
    setTimeout(fn, ms) { timers.set(++id, { fn, at: clock.now + ms }); return id; },
    clearTimeout(key) { timers.delete(key); },
  });
  const document = Object.assign(node("document"), { documentElement: { style: {} }, getElementById: node });
  class Connection {
    setDraw(callback) { draw = callback; }
    setMsgbox() {}
    start() {}
    switchDisplay() { transitions.push(["switch", sent.length]); }
    close() { transitions.push(["close", sent.length]); }
    inputMouse(mask, x, y) { sent.push([mask, x, y]); }
    inputKey(name, down, press, ...mods) { sent.push([name, down]); modifiers.push(mods); }
    inputString(value) { sent.push([value]); }
  }
  await loadClient("guest-viewer", {}, {
    Connection, window, document, location: new URL("http://localhost" + path),
    navigator: { language: "en" }, Option: class {}, matchMedia: () => ({ matches: touch }),
    sessionStorage: { removeItem() {}, getItem: key => key === "lumapier.connect.watch" ? null : JSON.stringify({ owner: "test", id: "test", peer_id: "test", issuedAt: Date.now() }) },
    localStorage: { getItem: key => key === "lumapier.web.session"
      ? JSON.stringify({ owner: "test", token: "test" }) : null, setItem() {} },
    performance: { now: () => clock.now },
  });
  const emit = (name, payload) => window.onGlobalEvent(JSON.stringify({ name, ...payload }));
  const canvas = node("#guest-canvas");
  canvas.getBoundingClientRect = () => { clock.reads++; return { left: 0, top: 0, width: 1000, height: 100 }; };
  const event = x => ({ pointerType: "mouse", pointerId: 1, buttons: 0, isPrimary: true,
    clientX: x, clientY: 20, preventDefault() {} });
  const move = (x, options) => canvas.pointermove({ ...event(x), ...options });
  const advance = time => {
    clock.now = time;
    for (const [key, timer] of timers) {
      if (timer.at <= clock.now) { timers.delete(key); timer.fn(); }
    }
  };
  const display = { x: -100, y: 5, width: 1001, height: 101 };
  emit("peer_info", { displays: JSON.stringify([display, { ...display, x: 100 }]) });
  move(0);
  draw({}, clock.now);
  assert.equal(sent.length, 0);
  return { node, emit, canvas, event, move, advance, draw, window, document, timers, sent, clock, captures, transitions, modifiers };
}

function watchEnv({ hash = "#watch", key = "lumapier.connect.watch", data = {}, mixed = false } = {}) {
  const sessionStorage = new Map();
  sessionStorage.set(key, JSON.stringify({ id: "desk", owner: "a", issuedAt: Date.now(), viewOnly: true, ...data }));
  if (mixed) sessionStorage.set("lumapier.connect", JSON.stringify({ id: "other", owner: "a", issuedAt: Date.now() }));
  return {
    location: new URL("http://localhost/webclient/viewer.html" + hash),
    sessionStorage: { getItem: key => sessionStorage.get(key), removeItem: key => sessionStorage.delete(key) },
    localStorage: { getItem: () => JSON.stringify({ owner: "a", token: "fixture" }) },
    store: sessionStorage,
  };
}

test("Watching requires its own one-shot handoff and cannot fall back to an interactive session", async () => {
  for (const options of [
    { hash: "" }, { key: "lumapier.connect" }, { hash: "", key: "lumapier.connect" },
    { data: { viewOnly: "true" } }, { data: { viewOnly: false } }, { mixed: true },
    { data: { owner: "b" } }, { data: { issuedAt: Date.now() - 30000 } },
  ]) {
    const env = watchEnv(options);
    assert.equal((await loadClient("guest", {}, env)).Client.webLaunch, undefined);
    assert.equal(env.store.size, 0);
  }
  const env = watchEnv();
  assert.equal((await loadClient("guest", {}, env)).Client.webLaunch.viewOnly, true);
  assert.equal(env.store.size, 0);
  assert.equal((await loadClient("guest", {}, env)).Client.webLaunch, undefined);
});

test("Watching requests no clipboard and never sends input, even when peer permits it", async () => {
  const sent = [], copied = [];
  const { Client } = await loadClient("connection", {
    isDesktop: () => true, copyToClipboard: text => copied.push(text), pushEvent() {}, msgbox() {},
  }, { ...watchEnv(), TextDecoder });
  const connection = new Client();
  const queue = [{ clipboard: { content: new Uint8Array([65]) } }, { misc: { close_reason: "Done" } }];
  connection._ws = { sendMessage: m => sent.push(m), next: () => queue.shift(), close() {} };
  connection._options = {};
  connection.login();
  assert.equal(sent.shift().login_request.option.disable_clipboard, 2);
  connection.handleMisc({ permission_info: { permission: 0, enabled: true } });
  connection.inputMouse(9, 30, 40);
  connection.inputKey("A", true, false, false, false, false, false);
  connection.inputString("文字");
  connection.ctrlAltDel();
  connection.lockScreen();
  await connection.inputOsPassword("fixture");
  connection.toggleOption("disable-clipboard");
  await connection.msgLoop();
  assert.deepEqual(sent, []);
  assert.deepEqual(copied, []);
});

test("Desktop local IME keeps layout switches and candidate selection local, then sends only confirmed text", async () => {
  for (const path of ["/webclient/viewer.html", "/webguest/"]) {
    const { node, canvas, event, sent, document, modifiers, advance } = await inputViewer(path, false);
    const field = node("#guest-text-input"), ime = node("#guest-ime");
    assert.equal(ime.hidden, false);
    assert.equal(ime.ariaPressed, "false");
    assert.equal(field.hidden, true);
    ime.click();
    assert.equal(ime.ariaPressed, "true");
    assert.equal(field.hidden, false);
    assert.equal(document.activeElement, field);
    node("#guest-display").focus();
    canvas.pointerdown(event(100));
    canvas.pointerup(event(100));
    assert.equal(document.activeElement, field);
    sent.length = 0;
    const localKey = (key, options = {}) => field.keydown({ key, ...options, preventDefault() { assert.fail(key); } });
    localKey("Shift");
    localKey(" ", { metaKey: true });
    localKey(" ", { ctrlKey: true });
    localKey("v", { ctrlKey: true });
    localKey("a");
    localKey("Enter", { keyCode: 229 });
    field.compositionstart();
    field.value = "zhong";
    field.input({ isComposing: true });
    for (const key of ["ArrowLeft", "ArrowDown", "Backspace", "Enter", "Escape", "1"]) localKey(key);
    assert.deepEqual(sent, []);
    field.compositionend({ data: "中" });
    field.value = "中";
    field.input({ inputType: "insertFromComposition" });
    advance(1);
    field.compositionstart();
    field.value = "quxiao";
    field.compositionend({ data: "" });
    field.value = "A";
    field.input({ inputType: "insertText" });
    assert.deepEqual(sent.splice(0), [["中"], ["A"]]);
    let blocked = 0;
    for (const key of ["a", "ArrowLeft", "Backspace", "Enter"]) {
      field.keydown({ key, altKey: false, ctrlKey: key === "a", shiftKey: false, metaKey: false,
        preventDefault() { blocked++; } });
    }
    assert.equal(blocked, 4);
    assert.deepEqual(modifiers[0], [false, true, false, false]);
    assert.deepEqual(sent.splice(0), [["a", true], ["a", false], ["LeftArrow", true], ["LeftArrow", false],
      ["Backspace", true], ["Backspace", false], ["Return", true], ["Return", false]]);
    ime.click();
    assert.equal(document.activeElement, canvas);
    assert.equal(field.hidden, true);
    canvas.keydown({ ...event(0), key: "Shift" });
    canvas.keyup({ ...event(0), key: "Shift" });
    assert.deepEqual(sent, [["Shift", true], ["Shift", false]]);
  }
});

test("Desktop local IME clears pending text across permission, display and session changes", async () => {
  for (const path of ["/webclient/viewer.html", "/webguest/"]) {
    const { node, emit, draw, sent, document, advance } = await inputViewer(path, false);
    const field = node("#guest-text-input"), ime = node("#guest-ime");
    ime.click();
    for (const interrupt of [
      () => { emit("permission", { keyboard: "false" }); assert.equal(ime.hidden, true);
        emit("permission", { keyboard: "true" }); field.focus(); },
      () => { emit("switch_display", { display: "1" }); assert.equal(ime.hidden, true);
        draw({}, 22); assert.equal(document.activeElement, field); },
      () => { field.compositionend({ data: "草稿" }); field.blur(); field.focus(); },
      () => { node("#guest-disconnect").click(); assert.equal(ime.hidden, true); },
    ]) {
      field.compositionstart();
      field.value = "草稿";
      interrupt();
      assert.equal(field.value, "");
      field.compositionend({ data: "草稿" });
      advance(25);
      assert.deepEqual(sent, []);
    }
  }
});

test("Web and guest viewers coalesce only absolute mouse hover and order it before input", async () => {
  for (const path of ["/webclient/viewer.html", "/webguest/"]) {
    const { node, emit, canvas, event, move, advance, draw, window, document, timers, sent, clock } = await inputViewer(path);

    // 1000 Hz for one second. Count both layout reads and protocol messages.
    for (let i = 0; i < 1000; i++) {
      advance(i);
      move(i);
      assert.ok(timers.size <= 1);
    }
    advance(1000);
    assert.deepEqual([clock.reads, sent.length, timers.size], [251, 251, 0]);
    assert.deepEqual(sent[0], [0, -100, 25]);
    assert.deepEqual(sent.at(-1), [0, 899, 25]);
    sent.length = 0;
    // A busy event loop can deliver a newer position before a due timer runs.
    move(90);
    clock.now += 5;
    move(91);
    advance(1010);
    assert.deepEqual(sent.splice(0), [[0, -9, 25]]);
    move(100);
    move(101);
    move(102);
    assert.deepEqual(sent, [[0, 0, 25]]);
    canvas.pointerdown(event(103));
    move(104, { buttons: 1 });
    move(105, { buttons: 1 });
    canvas.pointerup(event(106));
    assert.deepEqual(sent.splice(0), [[0, 0, 25], [0, 2, 25], [0, 3, 25], [9, 3, 25],
      [0, 4, 25], [0, 5, 25], [0, 6, 25], [10, 6, 25]]);
    move(110); move(111);
    canvas.wheel({ ...event(0), deltaY: 1 });
    move(112); move(113);
    canvas.keydown({ ...event(0), key: "a" });
    canvas.keyup({ ...event(0), key: "a" });
    move(114); move(115);
    canvas.paste({ ...event(0), clipboardData: { getData: () => "text" } });
    move(116); move(117);
    const field = node("#guest-text-input");
    field.focus();
    field.compositionstart();
    field.value = "文字";
    field.compositionend();
    advance(clock.now);
    assert.deepEqual(sent.splice(0), [[0, 10, 25], [0, 11, 25], [3, 0, -1], [0, 12, 25],
      [0, 13, 25], ["a", true], ["a", false], [0, 14, 25], [0, 15, 25], ["text"],
      [0, 16, 25], [0, 17, 25], ["文字"]]);
    for (const options of [{ pointerType: "touch" }, { pointerType: "pen" }, { shiftKey: true },
      { isPrimary: false }]) {
      move(120); move(121); move(122, options); move(123, options);
      assert.deepEqual(sent.splice(0).map(m => m[1]), [20, 21, 22, 23]);
    }
    document.pointerLockElement = canvas;
    move(124); move(125);
    document.pointerLockElement = null;
    assert.deepEqual(sent.splice(0).map(m => m[1]), [24, 25]);
    for (const reset of [canvas.blur, window.blur, window.resize, document.pointerlockchange, () => {
      document.hidden = true;
      document.visibilitychange();
      document.hidden = false;
    }, () => {
      emit("permission", { keyboard: "false" });
      move(132);
      emit("permission", { keyboard: "true" });
    }]) {
      move(130); move(131);
      reset();
      advance(clock.now + 10);
      assert.deepEqual(sent.splice(0), [[0, 30, 25]]);
    }
    move(140); move(141);
    node("#guest-display").value = "1";
    node("#guest-display").change();
    emit("switch_display", { display: "1" });
    move(142);
    draw({}, clock.now);
    advance(clock.now + 10);
    move(143); move(144);
    window.pagehide();
    advance(clock.now + 10);
    assert.deepEqual(sent, [[0, 40, 25], [0, 243, 25]]);
    assert.equal(timers.size, 0);
  }
});

test("Physical releases use the original letter and cannot outlive keyboard permission", async () => {
  for (const path of ["/webclient/viewer.html", "/webguest/"]) {
    const { canvas, event, emit, sent, window } = await inputViewer(path);
    const a = { ...event(0), code: "KeyA", key: "a" };
    const shift = { ...event(0), code: "ShiftLeft", key: "Shift" };
    canvas.keydown({ ...shift, shiftKey: true });
    canvas.keydown({ ...a, key: "A", shiftKey: true });
    canvas.keyup(shift);
    canvas.keyup(a);
    canvas.blur();
    assert.deepEqual(sent.splice(0), [["Shift", true], ["A", true], ["Shift", false], ["A", false]]);
    canvas.keydown(a);
    emit("permission", { keyboard: "false" });
    canvas.keyup(a);
    canvas.blur();
    window.blur();
    emit("permission", { keyboard: "true" });
    canvas.keydown({ ...a, repeat: true });
    canvas.keyup(a);
    assert.deepEqual(sent.splice(0), [["a", true]]);
    canvas.keydown(a);
    window.blur();
    canvas.keyup(a);
    assert.deepEqual(sent, [["a", true], ["a", false]]);
  }
});

test("Drag releases precede display changes and local close, and never replay after revocation", async () => {
  for (const path of ["/webclient/viewer.html", "/webguest/"]) {
    const { node, canvas, event, emit, draw, move, captures, transitions, sent } = await inputViewer(path);
    canvas.pointerdown({ ...event(101), button: 2 });
    move(102, { buttons: 2 });
    move(103, { buttons: 2 });
    canvas.pointercancel({ ...event(0), button: -1 });
    canvas.lostpointercapture(event(0));
    assert.deepEqual(sent.splice(0), [[0, 1, 25], [17, 1, 25], [0, 2, 25], [0, 3, 25], [18, 3, 25]]);
    canvas.pointerdown(event(104));
    emit("permission", { keyboard: "false" });
    assert.equal(captures.size, 0);
    canvas.blur();
    emit("permission", { keyboard: "true" });
    move(105, { buttons: 1 });
    canvas.pointerup(event(106));
    assert.deepEqual(sent.splice(0), [[0, 4, 25], [9, 4, 25]]);
    canvas.pointerdown(event(110));
    move(111, { buttons: 1 });
    node("#guest-display").value = "1";
    node("#guest-display").change();
    assert.deepEqual(transitions, [["switch", 4]]);
    assert.equal(captures.size, 0);
    emit("switch_display", { display: "1" });
    draw({}, 20);
    canvas.pointerup(event(112));
    assert.deepEqual(sent.splice(0), [[0, 10, 25], [9, 10, 25], [0, 11, 25], [10, 11, 25]]);
    canvas.pointerdown({ ...event(120), button: 1 });
    canvas.lostpointercapture(event(120));
    canvas.pointerup(event(121));
    assert.deepEqual(sent.splice(0), [[0, 220, 25], [33, 220, 25], [34, 220, 25]]);
    canvas.pointerdown(event(122));
    node("#guest-disconnect").click();
    assert.deepEqual(transitions.at(-1), ["close", 3]);
    assert.deepEqual(sent, [[0, 222, 25], [9, 222, 25], [10, 222, 25]]);
  }
});

test("Soft keyboard discards interrupted composition and sends Backspace on an empty field", async () => {
  for (const path of ["/webclient/viewer.html", "/webguest/"]) {
    const { node, emit, sent, event } = await inputViewer(path);
    assert.equal(node("#guest-ime").hidden, true);
    const field = node("#guest-text-input");
    const backspace = { ...event(0), inputType: "deleteContentBackward" };
    field.focus();
    field.compositionstart();
    field.value = "暂";
    field.input({ isComposing: true });
    field.beforeinput(backspace);
    emit("permission", { keyboard: "false" });
    assert.equal(field.value, "");
    assert.equal(field.hidden, true);
    field.beforeinput(backspace);
    emit("permission", { keyboard: "true" });
    field.focus();
    field.value = "暂";
    field.compositionend();
    field.value = "暂";
    field.input({ inputType: "insertFromComposition" });
    assert.equal(field.value, "");
    assert.deepEqual(sent, []);
    field.value = "后";
    field.input({ inputType: "insertText" });
    field.beforeinput(backspace);
    assert.deepEqual(sent.splice(0), [["后"], ["Backspace", true], ["Backspace", false]]);
    emit("permission", { clipboard: "false" });
    let blocked = false;
    field.paste({ preventDefault() { blocked = true; } });
    field.value = "paste";
    field.input({ inputType: "insertFromPaste" });
    assert.equal(blocked, true);
    assert.equal(field.value, "");
    field.compositionstart();
    field.value = "中";
    emit("switch_display", { display: "1" });
    field.compositionend();
    assert.equal(field.value, "");
    assert.deepEqual(sent, []);
  }
});

test("Video controls emit only supported quality and FPS fields, including when watching", async () => {
  const { Client } = await loadClient("connection", {}, watchEnv());
  const { Message } = (await loadClient("message")).Client;
  const client = new Client();
  const sent = [];
  client._options = {};
  client._ws = { sendMessage: payload => sent.push([...Message.encode(payload).finish()]) };
  for (const value of ["low", "balanced", "best", "other"]) client.setImageQuality(value);
  for (const value of [10, 15, 30, 60, -1, 0, NaN, 999]) client.setFrameRate(value);
  // Message.misc (19), Misc.option (7), OptionMessage.image_quality (1) / custom_fps (11).
  assert.deepEqual(sent, [[8, 2], [8, 3], [8, 4], [88, 10], [88, 15], [88, 30], [88, 60]]
    .map(field => [154, 1, 4, 58, 2, ...field]));
  assert.equal(client.getImageQuality(), "best");
});

test("Display updates never authorize a session or replace identity and selection", async () => {
  const events = [];
  const { Client } = await loadClient("connection", { pushEvent: (...values) => events.push(values), msgbox() {} }, watchEnv());
  const { Message, VideoFrame } = (await loadClient("message")).Client;
  const wire = Message.encode(Message.fromPartial({
    peer_info: { hostname: "changed", current_display: 0, displays: [{ x: -1440 }, { x: 0 }] },
  })).finish();
  assert.deepEqual([...wire.slice(0, 2)], [202, 1]);
  assert.equal(VideoFrame.decode(new Uint8Array([112, 3])).display, 3);
  const update = Message.decode(wire);
  const client = new Client();
  client.syncDisplays(update.peer_info);
  assert.equal(events.length, 0);
  client._peerInfo = { hostname: "original", current_display: 1, displays: [] };
  const replies = [update, { misc: { close_reason: "done" } }];
  client._ws = { next: () => replies.shift(), close() {} };
  await client.msgLoop();
  client.syncDisplays(update.peer_info);
  assert.equal(events.length, 1);
  assert.equal(events[0][0], "display_update");
  assert.equal(events[0][1].displays[0].x, -1440);
  assert.equal(client._peerInfo.hostname, "original");
  assert.equal(client._peerInfo.current_display, 1);
});
