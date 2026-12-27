const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const ExcelJS = require("exceljs");
const Papa = require("papaparse");
const ts = require("typescript");

const source = fs.readFileSync(path.join(__dirname, "../src/utils/tableExport/workbook.ts"), "utf8");
const compiled = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.CommonJS, esModuleInterop: true, target: ts.ScriptTarget.ES2020 },
});
const api = {};
new Function("require", "exports", compiled.outputText)(require, api);

async function readSheet(input) {
  const bytes = await api.encodeTable(input, "xlsx");
  const book = new ExcelJS.Workbook();
  await book.xlsx.load(bytes);
  return book.getWorksheet(1);
}

test("server CSV to Excel preserves identifiers, multiline text, quoted fields and literal formulas", async () => {
  const csv = new Blob(['\uFEFF编号,说明,备注\r\n00123,"上下\n两行","逗号,及""引号"""\r\n9,=1+1,\r\n']);
  const sheet = await readSheet({ csv });
  assert.equal(sheet.rowCount, 3);
  assert.equal(sheet.getCell("A2").value, "00123");
  assert.equal(sheet.getCell("B2").value, "上下\n两行");
  assert.equal(sheet.getCell("C2").value, '逗号,及"引号"');
  assert.equal(sheet.getCell("B3").type, ExcelJS.ValueType.String);
  assert.equal(sheet.getCell("B3").value, "=1+1");
});

test("SQL result export keeps numeric and boolean cell types beyond column Z", async () => {
  const headers = Array.from({length:28}, (_, i) => "Column " + i);
  const values = Array(28).fill(null);
  values[26] = 1.5;
  values[27] = false;
  const sheet = await readSheet({rows:[headers, values]});
  assert.equal(sheet.getCell("AA2").value, 1.5);
  assert.equal(sheet.getCell("AB2").value, false);
});

test("CSV remains readable and neutralizes spreadsheet formulas", async () => {
  const bytes = await api.encodeTable({rows:[["A","B"],["00123","=1+1"],["line\nbreak", 'a,"b"']]}, "csv");
  assert.deepEqual(Papa.parse(new TextDecoder().decode(bytes)).data, [["A","B"],["00123","'=1+1"],["line\nbreak",'a,"b"']]);
});

test("malformed CSV and oversized cells fail explicitly", async () => {
  await assert.rejects(api.encodeTable({csv:new Blob(['A\r\n"unclosed'])}, "xlsx"));
  await assert.rejects(api.encodeTable({rows:[["x".repeat(32768)]]}, "xlsx"), RangeError);
});

function loadTableHelper(file, modules = {}) {
  const content = fs.readFileSync(path.join(__dirname, "../src", file), "utf8");
  const exports = {};
  const { outputText } = ts.transpileModule(content, {
    compilerOptions: {module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020},
  });
  new Function("require", "exports", outputText)(id => modules[id] ?? require(id), exports);
  return exports;
}
const { collectTablePages } = loadTableHelper("components/admin/tablePages.ts", {"../../i18n": { t: s => s }});
const { templateCommands } = loadTableHelper("pages/system/email-templates/templateCommands.ts");

test("collect every page using the server cap and keep request order", async () => {
  const calls = [];
  const records = await collectTablePages(async (page, size) => {
    calls.push([page, size]);
    const start = (page - 1) * 2;
    const items = [0,1,2,3,4,5,6,7,8].slice(start, start + 2);
    return { items, page, page_size: 2, total: 9 };
  });
  assert.deepEqual(records, [0,1,2,3,4,5,6,7,8]);
  assert.deepEqual(calls, [[1,100],[2,2],[3,2],[4,2],[5,2]]);
});

test("changing or truncated results fail before writing a partial workbook", async () => {
  const read = async page => ({page, page_size: 2, total: 3, items: page === 1 ? [1,2] : []});
  await assert.rejects(collectTablePages(read), /查询结果已变化/);
  assert.deepEqual(await collectTablePages(async () => ({page: 1, page_size: 100, total: 0, items: []})), []);
  const abort = new AbortController();
  abort.abort();
  await assert.rejects(collectTablePages(read, abort.signal), {name: "AbortError"});
});

test("template command examples preserve quotes and use only a token variable", () => {
  const [curl, powershell] = templateCommands("https://demo.example", {id:7,variables:JSON.stringify([{name:"sender's name"}])});
  for (const {command} of [curl,powershell]) assert.match(command, /https:\/\/demo\.example\/api\/admin\/email-templates\/7\/send/);
  assert.match(curl.command, /Bearer \$API_TOKEN/);
  assert.ok(curl.command.includes("sender'\\''s name"));
  assert.match(powershell.command, /Bearer \$env:API_TOKEN/);
  assert.ok(powershell.command.includes("sender''s name"));
});

const { widthPreference, resizePair } = loadTableHelper("components/admin/tableWidths.ts");

test("column layouts have stable independent server keys per page, table and column set", () => {
  const id = widthPreference("/users", "list", ["id", "name"]);
  assert.match(id, /^table_widths_[a-f0-9]{16}$/);
  assert.equal(id, widthPreference("/users", "list", ["id", "name"]));
  assert.notEqual(id, widthPreference("/admins", "list", ["id", "name"]));
  assert.notEqual(id, widthPreference("/users", "detail", ["id", "name"]));
  assert.notEqual(id, widthPreference("/users", "list", ["id", "email"]));
});

test("resizing changes adjacent cells, bounds the result and preserves other columns", () => {
  const original = Object.freeze({ name: 100, value: 140, action: 80 });
  assert.deepEqual(resizePair(original, "name", "value", 32.3), { name: 132, value: 108, action: 80 });
  assert.equal(resizePair(original, "name", "value", 120).value, 48);
  assert.equal(resizePair(original, "name", "value", -200).name, 48);
  assert.equal(resizePair(original, "action", undefined, 3000).action, 2400);
});

test("column width cache isolates accounts, retains pending edits and ignores invalid storage", (t) => {
  const {widthCacheKey, readWidths, cacheWidths} = loadTableHelper("components/admin/tableWidths.ts");
  const previous = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, "localStorage", previous);
    else delete globalThis.localStorage;
  });
  const records = new Map();
  const storage = {getItem: key => records.get(key), setItem: (key, value) => records.set(key, value)};
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value: storage });
  const key = widthCacheKey("alice", "users");
  const change = {widths: {name: 172, address: 318}, pending: true};
  cacheWidths(key, change);
  assert.deepEqual(readWidths(key), change);
  assert.equal(readWidths(widthCacheKey("bob", "users")), undefined);
  assert.equal(readWidths(widthCacheKey("alice", "files")), undefined);
  for (const raw of ["oops", '{"pending":true,"widths":{"name":-1}}', '{"pending":false,"widths":{"__proto__":57}}']) {
    records.set(key, raw);
    assert.equal(readWidths(key), undefined);
  }
  storage.getItem = storage.setItem = () => {throw Error("private browsing")};
  assert.equal(readWidths(key), undefined);
  assert.doesNotThrow(() => cacheWidths(key, change));
});
