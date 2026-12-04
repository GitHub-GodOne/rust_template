const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");
const registry = require("../src/app/transactionCodes.json");

function load(source, globals) {
  const filename = path.join(__dirname,"../src",source+".ts");
  const code=ts.transpileModule(fs.readFileSync(filename,"utf8"),{
    compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022,esModuleInterop:true}
  }).outputText;
  const exports={};
  vm.runInNewContext(code,{exports, TextEncoder, ...globals});
  return exports;
}

test("local trace lookup reads legacy JSONL across UTF-8 boundaries and ignores unrelated lines", async () => {
  const {findDesktopTrace,traceId} = load("pages/system/logs/desktopTrace",{TextDecoder});
  const id = "feab21f9-d6e1-4c51-8e36-1168fc8e2ba0";
  const row = {trace_id:id.toUpperCase(), time:"2026-12-02T07:08:38+08:00", system:"桌面管理端",
    operation:"试查查询接口",code:"NETWORK_ERROR",service:"GET /api/admin/test?token=hidden",status:null};
  const file = new Blob(["x".repeat(65534),"中\n{invalid\n",JSON.stringify(row)]);
  const record = await findDesktopTrace(file, traceId(" "+id.toUpperCase()+" "), new AbortController().signal);
  assert.equal(record.service,"GET /api/admin/test");
  assert.equal(record.code,"NETWORK_ERROR");
  assert.equal(record.status,undefined);
  assert.equal(traceId("invalid"),"");
  assert.equal(await findDesktopTrace(file,"12345678-abcd-4abc-99ab-012345678901",new AbortController().signal),undefined);
});

test("transaction codes remain stable when a web menu is moved or translated",()=>{
  const {transactionCode}=load("app/transactionCode",{require:()=>registry});
  assert.equal(transactionCode("/admin/system/users","server-menu-21",{}),"410201");
  assert.equal(transactionCode("/admin/system/roles","roles",{}),"410202");
  assert.equal(transactionCode("/admin/system/users","server-menu-21",{users:"012345"}),"012345");
  assert.equal(transactionCode("/admin/system/customers","system-customers",{customers:"820001"}),"820001");
  assert.equal(new Set(Object.values(registry)).size,Object.keys(registry).length);
});

test("request, popup, searchable history and copied trace use the same ID",()=>{
  const data=new Map();
  const api=load("utils/diagnostics",{
    require:()=>({t:s=>s}),crypto:require("node:crypto").webcrypto,
    location:{pathname:"/admin/system/orders"},sessionStorage:{
      getItem:k=>data.get(k),setItem:(k,v)=>data.set(k,v),
    },
  });
  const id=api.requestId();
  const diagnostic=api.recordFailure("customer-private-text",{code:"ACCESS_DENIED",
    service:"GET /api/orders?ticket=private",traceId:id,status:403});
  const err=Object.assign(new Error(diagnostic.message),{diagnostic});
  api.reportError(err);
  api.reportError("fallback text",err);
  const state=api.diagnostics.snapshot();
  assert.equal(state.current.traceId,id);
  assert.equal(state.current.service,"GET /api/orders");
  assert.equal(state.history[0].traceId,id);
  const persisted=[...data.values()][0];
  assert.ok(!persisted.includes("private")&&!persisted.includes("ticket"));
  api.diagnostics.close();
  assert.equal(api.diagnostics.snapshot().current,undefined);
  api.diagnostics.history();
  assert.equal(api.diagnostics.snapshot().showingHistory,true);
});

test("invalid submit shows all field messages once without recording entered values", () => {
  const api = load("utils/diagnostics", {require: () => ({t: s => s})});
  const info = {values: {password: "secret"}, errorFields: [
    {errors: ["请输入账号"]}, {errors: ["请输入密码", "请输入密码"]},
  ]};
  api.reportFormValidation(info);
  api.reportError(info);
  assert.equal(api.diagnostics.snapshot().hint, "请输入账号\n请输入密码");
  assert.equal(api.diagnostics.snapshot().history.length, 0);
  api.diagnostics.close();
  assert.equal(api.diagnostics.snapshot().hint, undefined);
  api.reportError({...info, outOfDate: true});
  assert.equal(api.diagnostics.snapshot().current, undefined);
  assert.equal(api.diagnostics.snapshot().hint, undefined);
});

test("web required fields apply only to the configured CRUD endpoint and submitted keys", () => {
  const {requiredKeys} = load("app/formRequirements", {});
  const page = {key: "roles", fields: [
    {key: "name", edit: true, required: true},
    {key: "description", edit: true, required: true},
    {key: "id", edit: false, required: true},
  ], actions: [
    {operation: "Create", method: "Post", path: "admin/roles"},
    {operation: "Update", method: "Put", path: "admin/roles/{id}", fields: ["description"]},
  ]};
  assert.deepEqual([...requiredKeys(page, "Create")], ["name", "description"]);
  assert.deepEqual([...requiredKeys(page, "Update")], ["description"]);
  assert.deepEqual([...requiredKeys({...page, key: "unrelated"}, "Create")], []);
  assert.deepEqual([...requiredKeys({...page, native: true}, "Update")], []);
});
