const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const ts = require("typescript");
const { i18nRequire } = require("./support/i18n-stub.cjs");

const source = fs.readFileSync(path.join(__dirname, "../src/layouts/shortcuts/bindings.ts"), "utf8");
const { outputText } = ts.transpileModule(source, {compilerOptions: {module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022}});
const output = { exports: {} };
vm.runInNewContext(outputText, { exports: output.exports, require: i18nRequire });
const { actions, bindingFor, defaults, eventChord, normalizeConfig, validChord } = output.exports;

test("default bindings are distinct and portable", () => {
  const keys = actions.map(action => bindingFor(defaults, action)).filter(Boolean);
  assert.equal(keys.length, 6);
  assert.equal(new Set(keys).size, keys.length);
  for (const key of keys) assert.ok(validChord(key));
  const event = { code:"KeyK", shiftKey:true, altKey:true };
  assert.equal(eventChord({...event, ctrlKey:true}, false), "Mod+Alt+Shift+K");
  assert.equal(eventChord({...event, metaKey:true}, true), "Mod+Alt+Shift+K");
});

test("typing, composition, AltGr and reserved shortcuts pass through", () => {
  for (const event of [
    {code:"KeyK"}, {code:"KeyK", shiftKey:true}, {code:"KeyV", ctrlKey:true},
    {code:"KeyK", ctrlKey:true, altKey:true, isComposing:true},
    {code:"KeyK", ctrlKey:true, altKey:true, getModifierState: () => true},
    {code:"KeyK", ctrlKey:true, altKey:true, keyCode:229},
  ]) assert.equal(eventChord(event, false), null);
  assert.equal(eventChord({code:"F2"}, false), "F2");
});

test("disabled, cleared, remapped and page-specific bindings survive loading", () => {
  const config = normalizeConfig({enabled:false, bindings:{search:null, dock:"F8", "page:/admin/profile":"Alt+P", "tool:/admin/system/users#toolbar-create":"F9", invalid:"F8", theme:"garbage"}});
  assert.equal(config.enabled,false);
  assert.equal(bindingFor(config,actions.find(x=>x.id==="search")),null);
  assert.equal(bindingFor(config,actions.find(x=>x.id==="dock")),"F8");
  assert.deepEqual(Object.keys(config.bindings).sort(),["dock","page:/admin/profile","search","tool:/admin/system/users#toolbar-create"]);
  assert.equal(normalizeConfig(null).enabled,true);
});
