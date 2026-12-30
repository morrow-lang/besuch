// Writes the finished website to website/dist.
import { cpSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import releases from "./changelog.mjs";
import { articles, check } from "./changelog-page.mjs";
import { colored, doors, escape, prompt, recorded, start } from "./public/demo.js";
import { version } from "./version.mjs";

const file = (name) => new URL(name, import.meta.url);
const scripts = JSON.parse(readFileSync(file("demo.json"), "utf8"));
const report = scripts[0];
const { on, at } = start(report);
check(releases, version);

/** Colors for permission lines, comments and text in the sample script. */
const highlight = (source) =>
  source
    .split("\n")
    .map((line) => {
      if (/^\/\/ (allow|optional):/.test(line)) return `<span class="head-line">${escape(line)}</span>`;
      if (/^\s*\/\//.test(line)) return `<span class="com">${escape(line)}</span>`;
      return line.split(/("[^"]*")/).map((part, i) => (i % 2 ? `<span class="str">${escape(part)}</span>` : escape(part))).join("");
    })
    .join("\n");

// The page shows the part up to `main`; the whole file is on GitHub.
const source = report.source.slice(0, report.source.indexOf("fn help()")).trim();
const fill = {
  version,
  tabs: scripts
    .map((s, i) => `<button type="button" data-script="${s.name}" aria-pressed="${i === 0}">${s.file}</button>`)
    .join(""),
  doors: doors(report, on),
  prompt: prompt(report, on, at),
  source: highlight(source),
  output: colored(recorded(report, [true, true]).output),
  articles: articles(releases),
};
rmSync(file("dist"), { recursive: true, force: true });
cpSync(file("public"), file("dist"), { recursive: true });
cpSync(file("demo.json"), file("dist/demo.json"));
for (const page of ["index.html", "changelog.html"]) {
  const html = readFileSync(file(`dist/${page}`), "utf8").replace(/\{\{(\w+)\}\}/g, (all, name) => {
    if (!(name in fill)) throw Error(`${page} has an unknown placeholder ${all}`);
    return fill[name];
  });
  writeFileSync(file(`dist/${page}`), html);
}
console.log(`Built the website for Besuch ${version} in website/dist`);
