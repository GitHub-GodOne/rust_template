const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");
const source = fs.readFileSync(
  path.join(__dirname, "../src/pages/system/storage/lastStorage.ts"),
  "utf8",
);
function reload(values) {
  const exports = {};
  vm.runInNewContext(
    ts.transpileModule(source, {
      compilerOptions: {
        module: ts.ModuleKind.CommonJS,
        target: ts.ScriptTarget.ES2020,
      },
    }).outputText,
    {
      exports,
      require: () => ({}),
      localStorage: {
        getItem: (k) => values.get(k) ?? null,
        setItem: (k, v) => values.set(k, v),
      },
    },
  );
  return exports;
}
test("reload restores accessible per-account roots and per-profile buckets only", () => {
  const data = new Map();
  const { rememberStorage } = reload(data);
  rememberStorage("alice", "root", "photos");
  rememberStorage("alice", "bucket.1", 43);
  const { lastStorage } = reload(data);
  assert.equal(
    lastStorage("alice", "root", ["public", "photos"], "public"),
    "photos",
  );
  assert.equal(
    lastStorage("bob", "root", ["public", "photos"], "public"),
    "public",
  );
  assert.equal(lastStorage("alice", "root", ["public"], "public"), "public");
  assert.equal(lastStorage("alice", "bucket.1", [42, 43], 42), 43);
  assert.equal(lastStorage("alice", "bucket.2", [7, 43], 7), 7);
});
