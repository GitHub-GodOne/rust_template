// Generate the command palette from the checked-out engine, including
// built-ins absent from docs and special commands handled directly by the TUI.
const fs = require("node:fs");
const path = require("node:path");
const root = path.resolve(__dirname, "../../claurst");
const out = path.resolve(__dirname, "../src/pages/system/claurst/catalog.json");
const src = path.join(root, "src-rust/crates");
const read = (file) => fs.readFileSync(file, "utf8").replaceAll("\r", "");
// Main-repository checkouts may use a prebuilt CLAURST_BIN without sources.
if (!fs.existsSync(src) && fs.existsSync(out)) {
  const { version } = JSON.parse(read(out));
  console.log("Using bundled Claurst command catalog", version);
  process.exit(0);
}
const commands = new Map();
const add = (name, group, help = "", aliases = []) => {
  if (!/^[a-z0-9_-]+$/.test(name)) return;
  const previous = commands.get(name);
  commands.set(name, {
    name,
    group: previous?.group || group,
    help: help || previous?.help || "",
    aliases: aliases.length ? aliases : previous?.aliases || [],
  });
};
let group = "";
for (const line of read(path.join(root, "docs/commands.md")).split("\n")) {
  if (line.startsWith("## ")) group = line.slice(3);
  const m = line.match(/^### \/([\w-]+)/);
  if (m) add(m[1], group);
}
const cli = new Map(
  Object.entries({
    auth: "auth login | status | logout",
    codex: "codex login | list | switch | remove | logout",
    models: "models [provider] [--json] [--refresh] [--verbose]",
    accounts: "accounts",
    acp: "acp",
    upgrade: "upgrade [--version <version>] [--force]",
    "--help": "--help",
    "--version": "--version",
  }),
);
const dir = path.join(src, "commands/src");
for (const file of fs
  .readdirSync(dir, { recursive: true })
  .filter((x) => x.endsWith(".rs"))
  .sort()) {
  // Test modules provide fake implementations of SlashCommand.
  const rust = read(path.join(dir, file)).split(
    /^#\[cfg\(test\)\]\s*mod \w+\s*\{/m,
    1,
  )[0];
  for (const [, name, body] of rust.matchAll(
    /fn name\(&self\)\s*->\s*&str\s*\{\s*"([\w-]+)"\s*\}([\s\S]*?)(?=\n\})/g,
  )) {
    const desc = body.match(/fn description[^{]*\{\s*"([^"]+)"/)?.[1] || "";
    if (body.match(/fn usage\(/))
      cli.set(
        name,
        body.match(/fn usage[^{]*\{\s*"claurst ([^"]+)"/)?.[1] || name,
      );
    else {
      const list =
        body.match(/fn aliases[^{]*\{\s*vec!\[([^\]]*)\]/)?.[1] ?? "";
      add(
        name,
        "Claurst",
        desc,
        [...list.matchAll(/"([^"]+)"/g)].map((m) => m[1]),
      );
    }
  }
  for (const [, name, desc] of rust.matchAll(
    /slash_name:\s*"([\w-]+)"[^}]*?slash_description:\s*"([^"]+)"/g,
  ))
    add(name, "Claurst", desc);
}
const main = read(path.join(src, "cli/src/main.rs"));
const args = [
  ...main
    .slice(main.indexOf("struct Cli {"), main.indexOf("enum CliPermissionMode"))
    .matchAll(/#\[arg\(([^\]]+)\)\]\s*(\w+):/g),
].map(
  ([, attr, key]) =>
    attr.match(/long = "([^"]+)"/)?.[1] || key.replaceAll("_", "-"),
);
const version = read(path.join(root, "src-rust/Cargo.toml")).match(
  /^version = "([^"]+)"/m,
)[1];
if (commands.size < 90 || cli.size < 17 || args.length < 35)
  throw new Error("Review Claurst CLI command schema before packaging");
fs.mkdirSync(path.dirname(out), { recursive: true });
const data = `${JSON.stringify(
  {
    version,
    commands: [...commands.values()],
    cli: [...cli].map(([name, usage]) => ({ name, usage })),
    args,
  },
  null,
  2,
)}\n`;
if (!fs.existsSync(out) || read(out) !== data) fs.writeFileSync(out, data);
console.log(
  "Claurst",
  version,
  commands.size,
  "slash commands,",
  cli.size,
  "CLI actions,",
  args.length,
  "long options",
);
