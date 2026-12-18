const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");

function browserApi(client) {
  const file = path.join(__dirname, "../src/api/admin/remoteBrowser.ts");
  const { outputText } = ts.transpileModule(fs.readFileSync(file, "utf8"), {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2020,
    },
  });
  const exports = {};
  vm.runInNewContext(outputText, {
    exports,
    require: (id) => {
      if (id === "../auth") return { unwrap: (response) => response.data };
      assert.equal(id, "../client");
      return { apiClient: client };
    },
  });
  return exports;
}

test("stopping a browser preserves its profile unless erasure is explicitly requested", async () => {
  const actions = [];
  const api = browserApi({
    post: (url) => actions.push(["POST", url]),
    delete: (url) => actions.push(["DELETE", url]),
  });
  await api.closeBrowser({ id: "one", erase: false });
  await api.closeBrowser({ id: "two", erase: true });
  assert.deepEqual(actions, [
    ["POST", "/admin/remote-browser/instances/one/close"],
    ["DELETE", "/admin/remote-browser/instances/two"],
  ]);
});

test("a resume ticket identifies exactly one instance and a new browser omits it", async () => {
  const requested = [];
  const api = browserApi({
    post: (url, _, options) => {
      assert.equal(url, "/admin/remote-browser/tickets");
      requested.push(options.params.instance_id);
      return { data: { data: { ticket: "single-use" } } };
    },
  });
  assert.equal((await api.browserTicket("previous")).ticket, "single-use");
  await api.browserTicket();
  assert.deepEqual(requested, ["previous", undefined]);
});

function viewer(globals = {}) {
  const file = path.join(
    __dirname,
    "../src/pages/system/remote-browser/viewer.ts",
  );
  const { outputText } = ts.transpileModule(fs.readFileSync(file, "utf8"), {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2020,
    },
  });
  const exports = {};
  vm.runInNewContext(outputText, {
    exports,
    URL,
    ...globals,
    require: (id) => {
      assert.equal(id, "../vnc/remoteKeyboard");
      return { bindRemoteKeyboard: () => () => {} };
    },
  });
  return exports;
}

test("remote address bar allows web origins and rejects embedded credentials and internal schemes", () => {
  const { normalizeAddress } = viewer();
  assert.equal(normalizeAddress(" example.org "), "https://example.org/");
  assert.equal(normalizeAddress("intranet:8888/a"), "https://intranet:8888/a");
  assert.equal(normalizeAddress("http://[::1]:8080"), "http://[::1]:8080/");
  for (const address of [
    "",
    "file:///test",
    "chrome://settings",
    "javascript:1",
    "data:text/plain,x",
    "edge://about",
    "https://user:pass@host",
    "http://ab\ncd",
    `https://example.org/${"中".repeat(1000)}`,
  ]) {
    assert.equal(normalizeAddress(address), null);
  }
});

test("remote viewport ignores hidden tabs and bounds rendering cost", () => {
  const { viewport } = viewer();
  assert.equal(viewport({ clientWidth: 0, clientHeight: 512 }), null);
  const size = viewport({ clientWidth: 3840, clientHeight: 2160 });
  assert.equal(size.width, 1920);
  assert.equal(size.height, 1080);
  assert.equal(viewport({ clientWidth: 390, clientHeight: 170 }).height, 200);
});

test("a congested viewer keeps only the newest pending frame and clears on disconnect", async () => {
  const pending = [];
  const painted = [];
  const released = [];
  const { framePainter } = viewer({
    createImageBitmap: (frame) =>
      new Promise((resolve) =>
        pending.push(() =>
          resolve({
            width: 640,
            height: 480,
            frame,
            close: () => released.push(frame),
          }),
        ),
      ),
  });
  const painter = framePainter({
    getContext: () => ({
      drawImage: (image) => painted.push(image.frame),
      clearRect: () => painted.push("clear"),
    }),
  });
  painter.show(1);
  painter.show(2);
  painter.show(3);
  pending.shift()();
  await new Promise(setImmediate);
  painter.dispose();
  pending.shift()();
  await new Promise(setImmediate);
  painter.show(4);
  assert.deepEqual(released, [1, 3]);
  assert.deepEqual(painted, [1, "clear"]);
  assert.equal(pending.length, 0);
});
