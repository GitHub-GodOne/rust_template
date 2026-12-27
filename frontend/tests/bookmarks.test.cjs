const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const ts = require("typescript");

const source = fs.readFileSync(path.join(__dirname, "../src/pages/system/bookmarks/bookmarks.ts"), "utf8");
const api = {};
const {outputText} = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 },
});
new Function("exports", outputText)(api);

test("bookmarks normalize bare domains without dropping paths, fragments or custom ports", () => {
  assert.equal(api.parseSite(" EXAMPLE.org/docs?q=1#topic ").href, "https://example.org/docs?q=1#topic");
  assert.equal(api.parseSite("localhost:5155").href, "https://localhost:5155/");
  assert.equal(api.parseSite("http://[::1]:5155/").href, "http://[::1]:5155/");
});

test("bookmarks reject credentials, executable URLs, non-web protocols and multiple lines", () => {
  for (const input of ["", "just a note", "javascript:alert(1)", "data:text/plain,foo", "file:///C:/", "https://a:b@example.org", "ftp://example.org", "a.co\nb.co"]) {
    assert.equal(api.parseSite(input), undefined);
  }
});
