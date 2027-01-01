// Records what the real command says about each demo script, for every combination of
// switches. The website shows these recordings, so its demo cannot promise something else.
//
//   node website/record.mjs [path to besuch]          update website/demo.json
//   node website/record.mjs --check [path to besuch]  fail if it is out of date
import { execFileSync, spawnSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const here = (name) => fileURLToPath(new URL(name, import.meta.url));
const args = process.argv.slice(2);
const checking = args[0] === "--check";
const tool = args[checking ? 1 : 0] ?? here("../target/debug/besuch");

// Classes for the colors of the dark theme.
const CLASSES = {
  "38;2;161;175;194": "detail",
  "38;2;97;218;202": "action",
  "38;2;245;191;99": "caution",
  "38;2;255;137;127": "danger",
};

/** Split terminal output into [class, text] pairs. */
function spans(text) {
  const out = [];
  let kind = "";
  for (const [i, part] of text.split(/\x1b\[([\d;]*)m/).entries()) {
    if (i % 2) {
      const color = Object.keys(CLASSES).find((code) => part.endsWith(code));
      if (part === "0") kind = "";
      else if (color) kind = CLASSES[color];
      else if (part === "1") kind = "ink";
      else throw Error(`unknown style ${part}`);
    } else if (part) out.push([kind, part]);
  }
  return out;
}

const home = mkdtempSync(join(tmpdir(), "besuch-demo-"));
const work = join(home, "work");
const env = {
  PATH: process.env.PATH, HOME: home, LANG: "C.UTF-8", TERM: "xterm-256color",
  COLORTERM: "truecolor", BESUCH_THEME: "dark", GITHUB_TOKEN: "example",
};
const besuch = (list, extra) => {
  const done = spawnSync(tool, list, { cwd: work, encoding: "utf8", env: { ...env, ...extra } });
  if (done.error) throw done.error;
  // A script may fail when a part it needs is blocked. Its error is part of the demo.
  if (done.status > 1) throw Error(`besuch ${list.join(" ")}: ${done.stderr}`);
  return done.stdout + done.stderr;
};

function record(name, title, files) {
  const file = `${name}.mr`;
  const source = readFileSync(join(work, file), "utf8");
  const rules = [...source.matchAll(/^\/\/ (allow|optional): (.+?) because (.+)$/gm)].map(
    ([, how, rule, reason]) => ({ rule, reason, optional: how === "optional" }),
  );
  const shown = besuch(["show", file]);
  // Icons appear only together with colors. Each row starts with its switch and its icon.
  const styled = besuch(["show", file], { CLICOLOR_FORCE: "1" }).replace(/\x1b\[[\d;]*m/g, "");
  const icons = [...styled.matchAll(/^ {4}[●○] \S+ +(\p{Emoji_Presentation}) /gmu)].map(([, icon]) => icon);
  const rows = [...shown.matchAll(/^ {4}(?:on |off) {3}(.+?)(?: {2,}(.*?))? {2,}(\S+\.mr:\d+)$/gm)].map(
    ([, action, scope = "", place], i) => {
      if (/^optional$/.test(scope)) scope = "";
      return { ...rules[i], icon: icons[i], action, scope: scope.replace(/ {2}optional$/, ""), place };
    },
  );
  if (rows.length !== rules.length || icons.length !== rules.length) throw Error(`${file}: cannot read the permissions\n${shown}`);
  const states = {};
  for (let bits = 0; bits < 2 ** rows.length; bits++) {
    const on = rows.map((_, i) => Boolean(bits & (1 << i)));
    const block = rows.flatMap((row, i) => (on[i] ? [] : ["--block", row.rule]));
    const text = besuch(["show", ...block, file]);
    const verdict = text.match(/^ {2}(■+)□* {2}(\w+) +(.+)\n {9}Worst case {3}(.+)$/m);
    if (!verdict) throw Error(`${file}: cannot read the rating\n${text}`);
    const [, meter, level, reason, worst] = verdict;
    const cannot = text.match(/^ {9}It can’t {5}(.+)$/m)?.[1];
    states[on.map(Number).join("")] = {
      filled: meter.length, level, reason, worst, ...(cannot && { cannot }),
      output: spans(besuch(["run", "--accept", "critical", ...block, file, ...files], { CLICOLOR_FORCE: "1" })),
    };
  }
  return { name, title, file, args: files, source, rows, states };
}

try {
  mkdirSync(join(home, ".config"));
  cpSync(here("demo"), work, { recursive: true });
  // Two sample files with a known history.
  const git = (author, ...list) =>
    execFileSync("git", ["-c", "commit.gpgsign=false", "-c", `user.name=${author}`, "-c", "user.email=demo@example.org", ...list], { cwd: work, env, stdio: "pipe" });
  git("Demo", "init", "-q");
  for (const [author, file, lines] of [["Anika Müller", "README.md", 84], ["Sam Chen", "src/main.mr", 216]]) {
    mkdirSync(join(work, "src"), { recursive: true });
    writeFileSync(join(work, file), "line\n".repeat(lines));
    git(author, "add", file);
    git(author, "commit", "-qm", "demo");
  }
  const scripts = [
    record("report", "Counts lines", ["README.md", "src/main.mr"]),
    record("setup", "Sets up a computer", []),
    record("hello", "Says hello", []),
  ];
  const text = JSON.stringify(scripts, null, 1) + "\n";
  if (checking) {
    if (readFileSync(here("demo.json"), "utf8") !== text)
      throw Error("website/demo.json is out of date. Run: node website/record.mjs");
    console.log("The recorded demo matches the command.");
  } else {
    writeFileSync(here("demo.json"), text);
    console.log(`Recorded ${scripts.length} scripts.`);
  }
} finally {
  rmSync(home, { recursive: true, force: true });
}
