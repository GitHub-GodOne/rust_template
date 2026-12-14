const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");

const source = fs.readFileSync(path.join(__dirname, "../src/pages/system/rathole/tunnelForm.ts"), "utf8");
const compiled = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 },
}).outputText;
const out = {};
vm.runInNewContext(compiled, { exports: out, URL });
const { initialTunnel, parseTunnel, tunnelToml, validHost } = out;
const fields = { ...initialTunnel, controlHost:"::1", token:'demo "token" \\ here', firstPort: 9080 };

test("client and pool agree on per-protocol names, including IPv6 and escaped tokens", () => {
  for (const protocol of ["tcp", "udp"]) {
    const pool = tunnelToml("server", {...fields,protocol,lastPort:9082});
    const client = tunnelToml("client",{...fields,protocol,firstPort:9081});
    assert.ok(pool.includes("[server.services."+protocol+"_9081]"));
    assert.ok(client.includes("[client.services."+protocol+"_9081]"));
    assert.ok(client.includes('remote_addr = "[::1]:2333"'));
    assert.ok(!pool.includes("9083"));
    for(const [mode,toml] of [["client",client],["server",pool]]){
      const result = parseTunnel(mode,toml);
      assert.equal(result.token,fields.token);
      assert.equal(tunnelToml(mode,result),toml);
    }
  }
});

test("legacy service names round trip and lossy conversions stay in raw mode",()=>{
  const text = tunnelToml("client",{...fields,serviceName:"old_web"});
  assert.equal(parseTunnel("client",text).serviceName,"old_web");
  assert.equal(parseTunnel("client",text+"\n[client.transport]\ntype=\"tcp\""),undefined);
  assert.equal(parseTunnel("auto",text),undefined);
  assert.equal(parseTunnel("server",tunnelToml("server",{...fields,lastPort:9090}).replace("tcp_9082","custom")),undefined);
});

test("rejects invalid ranges, names and addresses",()=>{
  for(const lastPort of [7,9208,65536,Infinity]) assert.throws(()=>tunnelToml("server",{...fields,lastPort}));
  assert.throws(()=>tunnelToml("client",{...fields,serviceName:"x]\nfoo"}));
  assert.ok(validHost("localhost",false));
  assert.ok(validHost("[::1]",true));
  for(const host of ["hostname", "999.0.0.1", "127.0.0.1:1234", "http://a", ":::"]) assert.equal(validHost(host,true),false);
});
