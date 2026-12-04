const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");
const { i18n, i18nRequire } = require("./support/i18n-stub.cjs");
const axios = require("axios");

function makeClient(adapter, { confirmReauth = false } = {}) {
  let signOuts = 0;
  let reauthPrompts = 0;
  const state = {
    accessToken: "old-access",
    refreshToken: "old-refresh",
    signOut() {
      signOuts += 1;
      state.accessToken = null;
      state.refreshToken = null;
    },
    setTokens({ token, refreshToken }) {
      state.accessToken = token;
      state.refreshToken = refreshToken;
    },
  };
  const source = fs.readFileSync(path.join(__dirname, "../src/api/client.ts"), "utf8");
  const compiled = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 },
  }).outputText;
  const output = { exports: {} };
  const axiosModule = axios.create({ adapter });
  // Keep Axios' real interceptors and request handling, with an in-memory transport.
  axiosModule.create = (options) => axios.create({ ...options, adapter });
  axiosModule.isAxiosError = axios.isAxiosError;
  axiosModule.isCancel = axios.isCancel;
  axiosModule.default = axiosModule;
  vm.runInNewContext(compiled, {
    exports: output.exports,
    require(name) {
      if (/(^|\/)i18n$/.test(name)) return i18n;
      if (name === "../utils/diagnostics") return {requestId: require("node:crypto").randomUUID,
        recordFailure: (message,data)=>({message,...data})};
      if (name === "axios") return axiosModule;
      if (name === "../stores/auth") return { useAuthStore: { getState: () => state } };
      if (name === "./reauth")
        return {
          askForReauth: async () => {
            reauthPrompts += 1;
            return confirmReauth;
          },
        };
      throw new Error(`Unexpected import: ${name}`);
    },
  });
  return {
    client: output.exports.apiClient,
    state,
    signOuts: () => signOuts,
    reauthPrompts: () => reauthPrompts,
  };
}

function reauthRequired(config) {
  const response = { status: 403, data: { code: "REAUTH_REQUIRED", message: "confirm" }, config };
  throw new axios.AxiosError("forbidden", "ERR_BAD_REQUEST", config, undefined, response);
}

test("a sensitive request asks for the password once and is retried", async () => {
  let calls = 0;
  const session = makeClient(
    async (config) => {
      calls += 1;
      if (calls === 1) return reauthRequired(config);
      return { status: 200, data: { ok: true }, config };
    },
    { confirmReauth: true },
  );
  const response = await session.client.post("/admin/ssh/sessions", {});
  assert.equal(response.status, 200);
  assert.equal(calls, 2);
  assert.equal(session.reauthPrompts(), 1);
});

test("cancelling the password prompt fails the request without signing out", async () => {
  const session = makeClient(async (config) => reauthRequired(config));
  await assert.rejects(session.client.post("/admin/ssh/sessions", {}), (error) => {
    assert.equal(error.code, "REAUTH_CANCELLED");
    return true;
  });
  assert.equal(session.reauthPrompts(), 1);
  assert.equal(session.signOuts(), 0);
});

function fail(config, status, code = "ERR_BAD_RESPONSE") {
  const response = status ? { status, data: { message: "temporary failure" }, config } : undefined;
  throw new axios.AxiosError("failure", code, config, undefined, response);
}

for (const [name, status, code] of [
  ["refresh server error", 500, "ERR_BAD_RESPONSE"],
  ["refresh timeout", undefined, "ECONNABORTED"],
  ["refresh network failure", undefined, "ERR_NETWORK"],
]) {
  test(`${name} preserves tokens and reports the refresh failure`, async () => {
    const session = makeClient(async (config) => {
      if (config.url === "/api/auth/refresh") return fail(config, status, code);
      return fail(config, 401);
    });
    await assert.rejects(session.client.get("/auth/current"), (error) => {
      assert.equal(error.status, status);
      if (code === "ECONNABORTED") assert.match(error.message, /超时/);
      return true;
    });
    assert.equal(session.signOuts(), 0);
    assert.equal(session.state.refreshToken, "old-refresh");
  });
}

test("invalid refresh credentials clear the session", async () => {
  const session = makeClient(async (config) => fail(config, 401));
  await assert.rejects(session.client.get("/auth/current"));
  assert.equal(session.signOuts(), 1);
  assert.equal(session.state.refreshToken, null);
});

test("successful refresh retries with the new access token", async () => {
  let refreshes = 0;
  const session = makeClient(async (config) => {
    if (config.url === "/api/auth/refresh") {
      refreshes += 1;
      return { status: 200, data: { data: { token: "new-access", refresh_token: "new-refresh" } }, config };
    }
    if (config.headers.Authorization !== "Bearer new-access") return fail(config, 401);
    return { status: 200, data: { ok: true }, config };
  });
  const response = await session.client.get("/auth/current");
  assert.equal(response.status, 200);
  assert.equal(refreshes, 1);
  assert.equal(session.state.refreshToken, "new-refresh");
  assert.equal(session.signOuts(), 0);
});

test("late 401 from an old session cannot clear a newer login", async () => {
  const session = makeClient(async (config) => {
    session.state.accessToken = "new-login";
    session.state.refreshToken = "new-login-refresh";
    return fail(config, 401);
  });
  await assert.rejects(session.client.get("/auth/current"));
  assert.equal(session.signOuts(), 0);
  assert.equal(session.state.refreshToken, "new-login-refresh");
});

test("incorrect login does not refresh or clear an existing session", async () => {
  let refreshes = 0;
  const session = makeClient(async (config) => {
    if (config.url === "/api/auth/refresh") refreshes += 1;
    return fail(config, 401);
  });
  await assert.rejects(session.client.post("/auth/login", {}));
  assert.equal(refreshes, 0);
  assert.equal(session.signOuts(), 0);
});

test("API failures preserve the request ID accepted by the backend", async () => {
  const id = require("node:crypto").randomUUID();
  const session = makeClient(async config => {
    assert.match(config.headers["x-request-id"],/^[0-9a-f-]{36}$/);
    const response={status:409, headers:{"x-request-id":id},data:{message:"conflict",code:"CONFLICT"},config};
    throw new axios.AxiosError("conflict","ERR_BAD_REQUEST",config,undefined,response);
  });
  await assert.rejects(session.client.get("/admin/example?ticket=private"), error => {
    assert.equal(error.diagnostic.traceId,id);
    assert.equal(error.diagnostic.service,"GET /api/admin/example");
    assert.equal(error.code,"CONFLICT");
    return true;
  });
});
