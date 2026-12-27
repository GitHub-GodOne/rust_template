const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");

const file = path.join(
  __dirname,
  "../src/pages/system/remote-desktop/fullscreen.ts",
);
const { outputText } = ts.transpileModule(fs.readFileSync(file, "utf8"), {
  compilerOptions: {
    module: ts.ModuleKind.CommonJS,
    target: ts.ScriptTarget.ES2020,
  },
});
const api = {};
vm.runInNewContext(outputText, { exports: api });

function workspace() {
  const doc = new EventTarget();
  const target = { ownerDocument: doc };
  const changes = [];
  const update = (element) => {
    doc.fullscreenElement = element;
    doc.dispatchEvent(new Event("fullscreenchange"));
  };
  doc.exitFullscreen = async () => update(null);
  const create = () =>
    api.fullscreenController(target, (full) => changes.push(full));
  return { target, doc, changes, update, create };
}

test("a click requests native fullscreen synchronously and external exit resets the toolbar", async () => {
  const { target, doc, update, changes, create } = workspace();
  target.requestFullscreen = async () => update(target);
  const controller = create();
  controller.toggle();
  assert.equal(doc.fullscreenElement, target);
  await Promise.resolve();
  assert.equal(changes.at(-1), true);
  update(null);
  assert.equal(changes.at(-1), false);
  controller.toggle();
  controller.dispose();
  assert.equal(doc.fullscreenElement, null);
});

test("rejected or unsupported fullscreen falls back to a viewport that Escape can dismiss", async () => {
  for (const supported of [true, false]) {
    const { target, doc, changes, create } = workspace();
    if (supported)
      target.requestFullscreen = async () => {
        throw Error("denied");
      };
    const controller = create();
    controller.toggle();
    await Promise.resolve();
    assert.equal(changes.at(-1), true);
    doc.dispatchEvent(Object.assign(new Event("keydown"), { key: "Escape" }));
    assert.equal(changes.at(-1), false);
    controller.dispose();
  }
});

test("an inactive kept-alive workspace never exits another workspace's fullscreen", () => {
  const { doc, target, update, changes, create } = workspace();
  target.requestFullscreen = () => assert.fail("unexpected takeover");
  const controller = create();
  update(target);
  controller.toggle();
  controller.dispose();
  assert.deepEqual(changes, []);
  assert.equal(doc.fullscreenElement, target);
});

test("leaving a page during a pending request exits native fullscreen when it arrives", async () => {
  const { doc, target, changes, update, create } = workspace();
  let finish;
  target.requestFullscreen = () =>
    new Promise((resolve) => {
      finish = resolve;
    });
  const controller = create();
  controller.toggle();
  controller.dispose();
  update(target);
  finish();
  await Promise.resolve();
  assert.equal(doc.fullscreenElement, null);
  assert.deepEqual(changes, []);
});
