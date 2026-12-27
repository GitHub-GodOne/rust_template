const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");
const home = path.join(__dirname, "../src/pages/system/claurst");
const catalog = require(path.join(home, "catalog.json"));
const api = {};
const source = fs.readFileSync(path.join(home, "protocol.ts"), "utf8");
vm.runInNewContext(
  ts.transpileModule(source, {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
    },
  }).outputText,
  { exports: api, TextDecoder, require: () => ({ t: (text) => text }) },
);

test("the Web launcher catalogs the CLI, TUI and core flags", () => {
  assert.ok(!catalog.commands.some((c) => c.name.endsWith("-mock")));
  assert.ok(
    catalog.commands
      .find((c) => c.name === "config")
      .aliases.includes("settings"),
  );
  for (const k of [
    "mcp",
    "model",
    "connect",
    "goal",
    "review",
    "permissions",
    "diff",
    "skills",
    "fork",
    "voice",
    "help",
    "config",
    "hooks",
    "rewind",
    "export",
  ]) {
    assert.ok(
      catalog.commands.some((c) => c.name === k),
      k,
    );
  }
  for (const k of [
    "auth",
    "acp",
    "codex",
    "models",
    "accounts",
    "agents",
    "upgrade",
    "ide",
    "branch",
    "stats",
  ]) {
    assert.ok(
      catalog.cli.some((c) => c.name === k),
      k,
    );
  }
  for (const k of [
    "session-id",
    "max-budget-usd",
    "add-dir",
    "print",
    "input-format",
    "output-format",
    "fallback-model",
    "system-prompt-file",
    "agent",
  ]) {
    assert.ok(catalog.args.includes(k), k);
  }
});
test("CLI argv preserves spaces, nested JSON, Windows paths and empty arguments", () => {
  const line = String.raw`claurst --cwd "C:\Users\Test Folder" --json-schema '{"type":"object"}' ""`;
  assert.deepEqual(
    [...api.parseArgs(line)],
    [
      "--cwd",
      "C:\\Users\\Test Folder",
      "--json-schema",
      '{"type":"object"}',
      "",
    ],
  );
  assert.deepEqual(
    [...api.parseArgs('["--print","one\\ntwo"]')],
    ["--print", "one\ntwo"],
  );
  assert.throws(() => api.parseArgs('--cwd "bad'));
  assert.throws(() => api.parseArgs("[1]"));
});
test("session flags and repeatable directory arguments are not flattened", () => {
  const settings = {
    model: "test",
    extras: {
      "add-dir": "a\nb c",
      "max-turns": 5,
      verbose: true,
      "no-claude-md": false,
    },
  };
  assert.deepEqual(
    [...api.argumentsFor(settings, "my-id")],
    [
      "--model",
      "test",
      "--add-dir",
      "a",
      "--add-dir",
      "b c",
      "--max-turns",
      "5",
      "--verbose",
      "--session-id",
      "my-id",
    ],
  );
  assert.deepEqual(
    [...api.argumentsFor({ extras: { "json-schema": "{}" } }, undefined, true)],
    [],
  );
  assert.deepEqual([...api.argumentsFor(settings, "my-id", true)].slice(-2), [
    "--resume",
    "my-id",
  ]);
});
test("JSON lines preserve UTF-8 across arbitrary socket frames and flush the final record", () => {
  const rows = [];
  const feed = api.jsonLines((s) => rows.push(JSON.parse(s)));
  for (const byte of new TextEncoder().encode(
    '{"text":"中文"}\r\n{"end":true}',
  ))
    feed(Uint8Array.of(byte));
  feed();
  assert.deepEqual(rows, [{ text: "中文" }, { end: true }]);
});
test("ACP prompts, incremental output, explicit tool decisions and cancellation", () => {
  const sends = [];
  const approvals = [];
  let transcript = [];
  const client = api.createAcp("/work", {
    send: (s) => sends.push(JSON.parse(s)),
    decide: (d) => approvals.push(d),
    change: (update) => {
      transcript = api.applyUpdate(transcript, update);
    },
    done: () => {},
  });
  client.start([{ type: "text", text: "hello" }]);
  client.receive({ id: 1, result: {} });
  client.receive({ id: 2, result: { sessionId: "example" } });
  assert.deepEqual(
    sends.map((c) => c.method),
    ["initialize", "session/new", "session/prompt"],
  );
  for (const text of ["part", " two"])
    client.receive({
      method: "session/update",
      params: {
        update: { sessionUpdate: "agent_message_chunk", content: { text } },
      },
    });
  assert.equal(transcript[0].text, "part two");
  client.receive({
    method: "session/request_permission",
    id: 8,
    params: { options: [{ optionId: "reject_once" }] },
  });
  assert.equal(sends.length, 3);
  client.answer(approvals[0], "reject_once");
  assert.equal(sends.at(-1).id, 8);
  assert.equal(sends.at(-1).result.outcome.optionId, "reject_once");
  client.cancel();
  assert.equal(sends.at(-1).method, "session/cancel");
});

// An installed copy on PATH could have a different version. Only verify a
// local engine explicitly selected for this build, never a global install.
const binName = process.platform === "win32" ? "claurst.exe" : "claurst";
const engine =
  process.env.CLAURST_BIN ||
  ["debug", "release"]
    .map((profile) =>
      path.resolve(__dirname, "../../target/claurst-engine", profile, binName),
    )
    .find((bin) => fs.existsSync(bin));
test(
  "command palette includes every long option advertised by the native engine",
  {
    skip:
      !engine && "Build Claurst or supply CLAURST_BIN to compare native help",
  },
  () => {
    const { execFileSync } = require("node:child_process");
    const invoke = (flag) =>
      execFileSync(engine, [flag], {
        encoding: "utf8",
        timeout: 15000,
        windowsHide: true,
      });
    assert.equal(invoke("--version").trim(), `claurst ${catalog.version}`);
    const flags = new Set([
      ...catalog.cli.map((item) => item.name),
      ...catalog.args.map((name) => `--${name}`),
    ]);
    const advertised = [
      ...invoke("--help").matchAll(/^[ \t]*(?:-\w, )?(--[\w-]+)/gm),
    ];
    assert.ok(advertised.length > 35);
    for (const [, flag] of advertised) assert.ok(flags.has(flag), flag);
  },
);

test("tool dropdown preserves scoped rules, MCP names and argument boundaries", () => {
  const list = "Read, Bash(git status *) mcp__demo__foo,Read";
  const rules = [...api.toolRules(list)];
  assert.deepEqual(rules, ["Read", "Bash(git status *)", "mcp__demo__foo"]);
  assert.deepEqual(
    [
      ...api.argumentsFor({
        extras: {
          "allowed-tools": rules.join(","),
          "disallowed-tools": "Write,Edit",
        },
      }),
    ],
    [
      "--allowed-tools",
      "Read,Bash(git status *),mcp__demo__foo",
      "--disallowed-tools",
      "Write,Edit",
    ],
  );
});
test("reply suggestions require a question and do not consume ordinary code or steps", () => {
  assert.deepEqual(
    [...api.replyChoices("要哪个？\nA. 选项一\nB. 选项二")],
    ["选项一", "选项二"],
  );
  assert.deepEqual([...api.replyChoices("先后顺序\n1. one\n2. two")], []);
  assert.deepEqual([...api.replyChoices("Which?\n- ok\nsome explanation")], []);
});
test("bundled web engine exposes registered tools", { skip: !engine }, () => {
  const names = JSON.parse(
    require("node:child_process").execFileSync(
      engine,
      ["--web-tools-json-v2"],
      {
        encoding: "utf8",
        windowsHide: true,
        timeout: 15000,
      },
    ),
  );
  for (const n of [
    "Read",
    "Bash",
    "AskUserQuestion",
    "Agent",
    "WebFetch",
    "WebSearch",
  ])
    assert.ok(names.includes(n));
});

test("follow-ups always have useful defaults and cannot prefill a terminal command", () => {
  assert.deepEqual(
    [
      ...api.nextSteps(
        "```ts\nconst x = 1\n```\n下一步？\n1. **测试**\n2. 查看性能",
      ),
    ],
    ["测试", "查看性能"],
  );
  assert.deepEqual([...api.replyChoices("下一步？\n1. !danger\n2. /run")], []);
  assert.deepEqual([...api.replyChoices("```\nNext?\n1. a\n2. b")], []);
  assert.deepEqual(
    [...api.nextSteps("已完成")],
    ["用实例说明", "整理成行动清单"],
  );
  assert.equal(api.nextSteps("出现异常").length, 2);
  assert.equal(api.nextSteps("").length, 0);
});

test("system defaults pass through to chat and interactive terminal launches", () => {
  const settings = {
    permission: "bypass-permissions",
    effort: "high",
    extras: {},
  };
  for (const terminal of [false, true]) {
    const args = [...api.argumentsFor(settings, undefined, terminal)];
    assert.equal(args[args.indexOf("--effort") + 1], "high");
    assert.equal(
      args[args.indexOf("--permission-mode") + 1],
      "bypass-permissions",
    );
    assert.equal(args.filter((flag) => flag === "--permission-mode").length, 1);
  }
});

test("managed ACP restores the existing session and advances request IDs without resending", () => {
  const sent = [];
  const decisions = [];
  let completed = 0;
  const connection = api.createAcp("/project",{
    send: line => sent.push(JSON.parse(line)),
    change() {},
    decide: decision => decisions.push(decision),
    done: () => completed++,
  },true);
  connection.receive({id:1,result:{protocolVersion:1}});
  connection.receive({id:2,result:{sessionId:"existing"}});
  connection.receive({id:3,result:{stopReason:"end_turn"}});
  connection.replayTurn(6);
  connection.receive({method:"session/request_permission", id:43, params:{options:[{optionId:"yes"}]}});
  assert.equal(sent.length,0);
  assert.equal(decisions.length,1);
  connection.answer(decisions[0],"yes");
  assert.equal(sent[0].id,43);
  connection.receive({id:6,result:{stopReason:"end_turn"}});
  assert.equal(completed,2);
  connection.prompt([{type:"text",text:"next"}]);
  assert.equal(sent[1].params.sessionId,"existing");
  assert.equal(sent[1].id,7);
});

test("attachments enforce per-turn limits and retry uploads only in their original directory", async () => {
  const file = fs.readFileSync(path.join(home, "ChatAttachments.tsx"), "utf8");
  const source = ts.transpileModule(file, {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX },
  }).outputText;
  const exports = {};
  const calls = [];
  vm.runInNewContext(source, {
    exports,
    require: () => ({
      t: (label) => label,
      uploadManagedFile: async (entry, options) => {
        assert.equal(options.attachment, true);
        calls.push(options.root_key);
        if (calls.length === 2) throw new Error("interrupted");
        return { path: `${options.root_key}/${entry.name}` };
      },
    }),
  });
  const img = { type: "image/png", size: 3 * 1024 ** 2 };
  assert.throws(() => exports.canAttach([img, img]), /4 MiB/);
  assert.throws(() => exports.canAttach(Array(13).fill({ type: "text/plain" })), /12/);
  const docs = [{ name: "first.txt" }, { name: "second.txt" }];
  await assert.rejects(exports.prepareAttachments(docs, "one"), /interrupted/);
  const first = await exports.prepareAttachments(docs, "one");
  assert.deepEqual([...first.paths], ["one/first.txt", "one/second.txt"]);
  await exports.prepareAttachments(docs, "two");
  assert.deepEqual(calls, ["one", "one", "one", "two", "two"]);
});

test("chat attachments display original names and ignore unrelated or unsafe paths", () => {
  const file = "claurst-attachments/" + "a".repeat(32) + "-my report.txt";
  const user = api.attachmentPrompt("Summarize", [file]).slice(0,-JSON.stringify(file).length);
  const display = api.workspaceAttachments(user + JSON.stringify(file));
  assert.equal(display.prompt,"Summarize");
  assert.equal(display.files[0].path,file);
  assert.equal(display.files[0].name,"my report.txt");
  for (const path of ["other.txt",file + "/extra.txt",file + "\\wrong", "../" + file]) {
    assert.equal(api.workspaceAttachments(user + JSON.stringify(path)).files.length,0);
  }
});
