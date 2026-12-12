const assert = require("node:assert/strict");
const test = require("node:test");
const { runInNewContext } = require("node:vm");
const { build } = require("vite");

async function loadClient(entry = "connection", globals = { isDesktop: () => true }) {
  const [bundle] = await build({
    configFile: false,
    logLevel: "error",
    build: {
      write: false,
      minify: false,
      lib: { entry: `src/${entry}.ts`, name: "Client", formats: ["iife"] },
      rollupOptions: { external: ["./globals"], output: { globals: () => "globals" } },
    },
  });
  const context = { location: new URL("http://localhost/webclient/"), globals, crypto };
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
