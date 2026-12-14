const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");

const source = fs.readFileSync(path.join(__dirname, "../src/pages/system/im/messageLinks.ts"), "utf8");
const { outputText } = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020, esModuleInterop: true },
});
const api = {};
vm.runInNewContext(outputText, { exports: api, require, URL });
function matches(text) {
  return Array.from(api.messageLinks(text), ({ start, end, href }) => [text.slice(start, end), href]);
}

test("CJK prose, emoji and balanced URL punctuation keep their original offsets", () => {
  assert.deepEqual(matches("😊见https://example.com/教程?q=1，另见（www.example.org/a_(b)）。"), [
    ["https://example.com/教程?q=1", "https://example.com/%E6%95%99%E7%A8%8B?q=1"],
    ["www.example.org/a_(b)", "https://www.example.org/a_(b)"],
  ]);
});

test("HTTP, HTTPS and bare domains link while email and other protocols stay as text", () => {
  assert.deepEqual(matches("HTTP://localhost:5155/x\nexample.com。 mailto:me@example.org ftp://example.org/a javascript:alert(1)"), [
    ["HTTP://localhost:5155/x", "http://localhost:5155/x"],
    ["example.com", "https://example.com/"],
  ]);
  assert.deepEqual(matches("<script>alert(1)</script>"), []);
});
