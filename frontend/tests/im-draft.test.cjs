const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const ts = require("typescript");
const vm = require("node:vm");

function fixture() {
  const data = new Map();
  const storage = {
    getItem: key => data.get(key) ?? null,
    setItem: (key, value) => data.set(key, value),
    removeItem: key => data.delete(key),
  };
  const window = Object.assign(new EventTarget(), { localStorage: storage });
  const exports = {};
  const source = fs.readFileSync(path.join(__dirname, "../src/pages/system/im/imDraft.ts"), "utf8");
  const compiled = ts.transpileModule(source, {compilerOptions: {module: ts.ModuleKind.CommonJS}}).outputText;
  vm.runInNewContext(compiled, {exports, require, window, EventTarget, Event});
  return { storage, data, window, draft: exports.conversationDraft };
}

test("drafts survive reopening, stay private to each viewer and chat, and preserve new edits on late acknowledgement", () => {
  const {draft} = fixture();
  const chat = draft(7, 1);
  let changes = 0;
  const detach = chat.subscribe(() => changes++);
  chat.write("first\nline ");
  assert.equal(draft(7, 1).read(), "first\nline ");
  assert.equal(draft(7, 2).read(), "");
  assert.equal(draft(8, 1).read(), "");
  draft(7, 1).write("next message");
  chat.clearSent("first\nline ");
  assert.equal(chat.read(), "next message");
  chat.clearSent("next message");
  assert.equal(draft(7, 1).read(), "");
  assert.equal(changes, 3);
  detach();
});

test("storage failures keep the draft available when navigating between chats", () => {
  const {draft, storage} = fixture();
  storage.setItem = () => { throw new Error("quota"); };
  draft(9, 3).write("unsent");
  assert.equal(draft(9, 3).read(), "unsent");
  draft(9, 3).clearSent("unsent");
  assert.equal(draft(9, 3).read(), "");
});

test("a storage change from another tab updates only the matching conversation preview", () => {
  const { data, draft, window, storage } = fixture();
  const one = draft(7, 1), two = draft(7, 2);
  one.write("old");
  const key = [...data.keys()][0];
  const seen = [];
  const offOne = one.subscribe(() => seen.push(one.read()));
  const offTwo = two.subscribe(() => seen.push("wrong chat"));
  storage.setItem(key, "new in another tab");
  window.dispatchEvent(Object.assign(new Event("storage"), { key, storageArea: storage }));
  assert.deepEqual(seen, ["new in another tab"]);
  offOne();
  offTwo();
});
