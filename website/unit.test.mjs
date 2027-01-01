import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";
import releases from "./changelog.mjs";
import { articles, check, inline, notes } from "./changelog-page.mjs";
import { needsWord, prompt, recorded, start } from "./public/demo.js";
import { version } from "./version.mjs";
import worker from "./worker.mjs";

const at = (path) => fileURLToPath(new URL(path, import.meta.url));
const scripts = JSON.parse(readFileSync(at("demo.json"), "utf8"));

test("the demo has a recording for every combination of switches", () => {
  for (const script of scripts) {
    const count = 2 ** script.rows.length;
    assert.equal(Object.keys(script.states).length, count);
    for (let n = 0; n < count; n++) {
      const on = script.rows.map((_, i) => Boolean(n & (1 << i)));
      const state = recorded(script, on);
      assert.ok(state.level && state.reason && state.worst && state.output.length, script.name + on);
      const shown = prompt(script, on, 0);
      assert.equal(shown.includes("data-answer"), !needsWord(state));
      assert.equal(shown.includes("</span> run</span>"), state.filled < 4);
      assert.equal(Boolean(state.cannot), state.filled < 4, script.name + on);
    }
  }
});

test("optional access starts off, as for a script from GitHub", () => {
  for (const script of scripts) assert.deepEqual(start(script).on, script.rows.map((row) => !row.optional));
});

test("the changelog covers this version and refuses mistakes", () => {
  check(releases, version);
  assert.match(articles(releases), new RegExp(`id="v${version.replaceAll(".", "\\.")}"`));
  assert.match(notes(releases[0]), /^First release|## New/m);
  const entry = { version: "1.0.0", date: "2027-01-02", title: "A", new: ["b"] };
  for (const wrong of [
    { version: "1.0" }, { date: "2027-02-31" }, { new: [] }, { new: [" "] }, { news: ["b"] }, { new: ["`open"] }, { title: "[a](http://b)" },
  ]) assert.throws(() => check([{ ...entry, ...wrong }], "1.0.0"));
  assert.throws(() => check([entry], "1.0.1"), /1\.0\.1/);
  assert.throws(() => check([entry, { ...entry, version: "1.0.0" }], "1.0.0"), /older/);
  assert.equal(inline("`<a>` & [x](https://y.z)"), '<code>&lt;a&gt;</code> &amp; <a href="https://y.z">x</a>');
});

test("only fixed, empty, same-origin POSTs reach the private counters", async () => {
  const origin = "https://besuch.nheer.io";
  const calls = [];
  const limits = [];
  const env = {
    COUNTERS: { record: async (action) => calls.push(action) > 0 },
    EVENT_LIMIT: { limit: async ({ key }) => ({ success: limits.push(key) > 0 }) },
  };
  const send = async (action, headers = {}, options = {}) =>
    (
      await worker.fetch(
        new Request((options.origin ?? origin) + "/_events/" + action, {
          method: "POST",
          headers: { Origin: origin, "Sec-Fetch-Site": "same-origin", "X-Site-Event": "1", ...headers },
          ...options,
        }),
        env,
      )
    ).status;
  for (const headers of [
    { DNT: "1" },
    { "Sec-GPC": "1" },
    { Origin: "https://example.org" },
    { "Sec-Fetch-Site": "same-site" },
    { "User-Agent": "HeadlessChrome" },
    { "User-Agent": "Googlebot/2.1" },
    { "X-Site-Event": "0" },
  ])
    assert.equal(await send("view", headers), 204);
  assert.equal(await send("run", {}, { body: "private text" }), 204);
  assert.equal(await send("view", {}, { origin: "https://besuch.example.workers.dev" }), 204);
  assert.equal(await send("view?task=test"), 404);
  for (const action of ["other", "edit/1", "", "constructor"]) assert.equal(await send(action), 404);
  assert.equal(await send("view", {}, { method: "GET" }), 405);
  assert.deepEqual([calls, limits], [[], []]);
  const actions = ["view", "switch", "run", "install", "github"];
  for (const action of actions) assert.equal(await send(action), 204);
  assert.deepEqual([calls, limits], [actions, actions]);
  env.EVENT_LIMIT.limit = async () => ({ success: false });
  assert.equal(await send("view"), 204);
  assert.deepEqual(calls, actions);
  env.EVENT_LIMIT.limit = async () => {
    throw Error("unavailable");
  };
  assert.equal(await send("view"), 503);
});

test("the production configuration needs a Worker name and keeps it out of Git", () => {
  const file = at(".wrangler/production.json");
  const kept = existsSync(file) ? readFileSync(file) : null;
  const configure = (name) => spawnSync(process.execPath, [at("config.mjs")], { env: { ...process.env, COUNTER_SERVICE: name } }).status;
  try {
    assert.notEqual(configure(""), 0);
    assert.notEqual(configure("https://example.org"), 0);
    assert.equal(configure("example-counters"), 0);
    const config = JSON.parse(readFileSync(file, "utf8"));
    assert.deepEqual(config.services, [{ binding: "COUNTERS", service: "example-counters", entrypoint: "BesuchMetrics" }]);
    assert.equal(config.name, "besuch");
    assert.equal(config.main, "../worker.mjs");
    assert.equal(config.assets.directory, "../dist");
    assert.deepEqual(config.ratelimits, [{ name: "EVENT_LIMIT", namespace_id: "30122601", simple: { limit: 120, period: 60 } }]);
    assert.deepEqual([config.workers_dev, config.preview_urls], [false, false]);
    assert.deepEqual(config.routes, [{ pattern: "besuch.nheer.io", custom_domain: true }]);
    // The container that runs these tests on GitHub has no Git.
    assert.ok([0, null].includes(spawnSync("git", ["check-ignore", "-q", file], { cwd: at("..") }).status));
  } finally {
    if (kept) writeFileSync(file, kept, { mode: 0o600 });
    else rmSync(file, { force: true });
  }
});
