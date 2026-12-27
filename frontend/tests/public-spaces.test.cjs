const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");

function load(relative, context) {
  const source = fs.readFileSync(path.join(__dirname, "../src", relative), "utf8");
  const exports = {};
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: {module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020},
  });
  vm.runInNewContext(outputText, {
    exports, require: () => ({ t: (text) => text }), ...context,
  });
  return exports;
}

test("share URLs only advertise configured endpoints, including IPv6 literals", () => {
  const { publicLinks } = load("api/admin/publicSpaces.ts", {
    window: { location: new URL("https://[::1]:5155/admin/system/storage") },
  });
  const room = {slug: "my-team", on_main: true, port: 8088, password: "never-in-url"};
  assert.deepEqual([...publicLinks(room)], [
    "https://[::1]:5155/public/share/my-team", "http://[::1]:8088/",
  ]);
  assert.deepEqual([...publicLinks({...room, on_main: false})], ["http://[::1]:8088/"]);
  assert.deepEqual([...publicLinks({...room, port: null})], [
    "https://[::1]:5155/public/share/my-team",
  ]);
});

test("guest requests use only the scoped cookie and keep passwords out of URLs", async () => {
  const seen = [];
  const { guestRequest } = load("pages/public/guest.ts", {
    fetch: async (url, options) => {
      seen.push({url,options});
      return {ok:true,status:200,json: async () => ({success:true,data:42})};
    },
  });
  const url = "/public/spaces/example";
  assert.equal(await guestRequest(url, {password:"test value"}),42);
  await guestRequest(url+"/messages");
  assert.equal(seen[0].url, url);
  assert.equal(JSON.parse(seen[0].options.body).password, "test value");
  assert.equal(seen[0].options.method,"POST");
  assert.equal(seen[1].options.body,undefined);
  for(const {options} of seen) {
    assert.equal(options.credentials, "same-origin");
    assert.equal(options.cache, "no-store");
    assert.equal(options.redirect, "error");
    assert.equal(new Headers(options.headers).has("Authorization"),false);
  }
});

test("failed guest sessions expose an HTTP status without invoking admin login", async () => {
  const {guestRequest,GuestError} = load("pages/public/guest.ts", {
    fetch: async () => ({ok:false,status:401,json:async()=>({message:"expired"})}),
  });
  await assert.rejects(guestRequest("/public/spaces/example/messages"),
    e=>e instanceof GuestError && e.status===401 && e.message==="expired");
});

test("guest multipart uploads use scoped cookies and let the browser set the boundary",async()=>{
  const {guestUpload}=load("pages/public/guest.ts",{
    FormData,
    fetch: async (url,options)=>{
      assert.equal(url,"/public/spaces/demo/attachments");
      assert.equal(options.credentials,"same-origin");
      const headers=new Headers(options.headers);
      assert.equal(headers.get("X-Public-Space"),"1");
      assert.equal(headers.has("Authorization"),false);
      assert.equal(headers.has("Content-Type"),false);
      assert.ok(options.body instanceof FormData);
      assert.equal(await options.body.get("file").text(),"sample");
      return {ok:true,status:200,json:async()=>({success:true,data:123})};
    },
  });
  assert.equal(await guestUpload("/public/spaces/demo/attachments",new Blob(["sample"])),123);
});
