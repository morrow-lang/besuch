const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { chromium, webkit } = require("playwright");

const origin = "https://besuch.nheer.io";
const live = process.argv.includes("--live");
const policy = fs.readFileSync(path.join(__dirname, "public/_headers"), "utf8")
  .match(/Content-Security-Policy: (.*)/)[1];
const install = "brew install niklas-heer/tap/besuch";
const errors = [];

async function open(browser, options = {}, mode = "", page = "/#demo") {
  const tab = await browser.newPage({ reducedMotion: "reduce", ...options });
  tab.setDefaultTimeout(5000);
  tab.on("pageerror", (e) => errors.push(e.message));
  tab.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  tab.on("request", (r) => {
    const url = new URL(r.url());
    if (url.origin !== origin || url.pathname.startsWith("/_events/")) errors.push(url.pathname);
  });
  if (!live) await tab.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== origin || url.pathname.startsWith("/_events/")) return route.abort();
    const name = { "/": "index.html", "/changelog": "changelog.html" }[url.pathname] ?? url.pathname;
    return route.fulfill({ path: path.join(__dirname, "dist", name), headers: { "content-security-policy": policy } });
  });
  if (mode) await tab.addInitScript((mode) => {
    Object.defineProperties(navigator, {
      webdriver: { value: mode === "automated" },
      doNotTrack: { value: mode === "dnt" ? "1" : "0" },
      globalPrivacyControl: { value: mode === "gpc" },
    });
    if (mode === "hidden") Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
    window.sent = [];
    const real = window.fetch;
    window.fetch = (url, init) => {
      if (!url.startsWith("/_events/")) return real(url, init);
      window.sent.push([url, init]);
      return Promise.reject(Error("Offline"));
    };
    document.addEventListener("click", (e) => { if (e.target.closest("a")) e.preventDefault(); });
  }, mode);
  const response = await tab.goto(origin + page);
  assert.equal(response.status(), 200);
  assert.equal(response.headers()["content-security-policy"], policy);
  if (live) {
    assert.equal(response.headers()["referrer-policy"], "no-referrer");
    assert.equal(response.headers()["set-cookie"], undefined);
  }
  if (page === "/#demo") await tab.waitForSelector("#run:not([hidden])");
  return tab;
}

async function accessibility(page) {
  await page.evaluate(fs.readFileSync(require.resolve("axe-core/axe.min.js"), "utf8"));
  assert.deepEqual(await page.evaluate(async () =>
    (await window.axe.run()).violations.map((v) => [v.id, v.nodes.map((n) => n.target)])), []);
}

const wide = (page) => page.evaluate(() => [...document.querySelectorAll("body,main,section,header,footer,.copy,.term,.hall,.act,.door,nav,h1,h2")]
  .filter((el) => el.scrollWidth > el.clientWidth + 1).map((el) => el.id || el.className || el.nodeName));

async function desktop(browser) {
  const page = await open(browser, { viewport: { width: 1440, height: 900 } });
  const screen = () => page.innerText("#screen");
  for (const href of ["https://nheer.io/?v=1", "https://github.com/morrow-lang/besuch", "https://nheer.com/imprint/", "/changelog"])
    assert.ok(await page.locator(`a[href="${href}"]`).count(), href);
  await accessibility(page);

  // Keyboard, as in the terminal: Enter alone runs nothing. Switch git on, then choose Run.
  await page.focus("#screen");
  assert.match(await screen(), /Low/);
  await page.keyboard.press("Enter");
  assert.match(await page.innerText(".out"), /Not run/);
  await page.click("#again");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Space");
  assert.match(await screen(), /High/);
  assert.equal(await page.locator(".door[aria-checked=true]").count(), 2);
  assert.match(await page.innerText("#say"), /Danger: High/);
  await page.keyboard.press("y");
  assert.equal(await page.locator(".out").count(), 0);
  await page.keyboard.press("Enter");
  assert.equal(await page.locator(".out").count(), 0);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  assert.match(await page.innerText(".out"), /Last changed by/);
  await accessibility(page);
  await page.click("#again");
  await page.keyboard.press("y");
  assert.doesNotMatch(await page.innerText(".out"), /Last changed by/);

  // Every switch combination of every script can be reached and run.
  const scripts = JSON.parse(fs.readFileSync(path.join(__dirname, "demo.json"), "utf8"));
  for (const script of scripts) for (const [key, state] of Object.entries(script.states)) {
    await page.click(`[data-script=${script.name}]`);
    for (const [i, wanted] of [...key].entries()) {
      const door = page.locator(`.door[data-row="${i}"]`);
      if (await door.getAttribute("aria-checked") !== String(wanted === "1")) await door.click();
    }
    assert.ok((await screen()).includes(state.level), script.name + key);
    if (state.filled > 4) {
      await page.fill("#word", "ruin");
      await page.press("#word", "Enter");
      assert.equal(await page.locator(".out").count(), 0);
      await page.fill("#word", "run");
      await page.press("#word", "Enter");
    } else await page.click("#run");
    assert.equal(await page.textContent(".out"), state.output.map((part) => part[1]).join(""));
  }
  for (const width of [320, 375, 390, 430, 620, 621, 768, 900, 901, 1041, 1280, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    for (const script of scripts) {
      await page.click(`[data-script=${script.name}]`);
      assert.deepEqual(await wide(page), [], width + " " + script.name);
    }
  }
  if (live) assert.equal((await page.request.get(origin + "/unknown-page/")).status(), 404);
  assert.deepEqual(await page.context().cookies(), []);
  await page.close();
}

async function changelog(browser) {
  const page = await open(browser, { viewport: { width: 1280, height: 900 } }, "", "/changelog");
  assert.match(await page.innerText("main"), /0\.1\.0/);
  await accessibility(page);
  for (const width of [320, 390, 768, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    assert.deepEqual(await wide(page), [], "changelog " + width);
  }
  await page.close();
}

async function touch(browser) {
  const page = await open(browser, { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  await page.tap("[data-script=setup]");
  await page.tap(".door >> nth=0");
  await page.tap("[data-script=report]");
  await page.tap("#run");
  assert.match(await page.innerText(".out"), /Line report/);
  await page.tap("#again");
  assert.equal(await page.locator(".out").count(), 0);
  await page.close();
}

async function plain(browser) {
  const page = await browser.newPage({ javaScriptEnabled: false });
  await page.setContent(fs.readFileSync(path.join(__dirname, "dist/index.html"), "utf8"));
  assert.match(await page.innerText("#screen"), /Worst case/);
  assert.equal(await page.locator("#run").isVisible(), false);
  await page.close();
}

async function privacy(browser) {
  for (const mode of ["normal", "automated", "dnt", "gpc", "hidden"]) {
    const page = await open(browser, {}, mode);
    if (mode === "hidden") {
      assert.deepEqual(await page.evaluate(() => window.sent), []);
      await page.evaluate(() => {
        delete document.visibilityState;
        document.dispatchEvent(new Event("visibilitychange"));
      });
    }
    await page.evaluate(() => Object.defineProperty(navigator, "clipboard",
      { value: { writeText: async (value) => { window.copied = value; } } }));
    await page.click(".door >> nth=0");
    await page.click(".door >> nth=0");
    await page.click("#run");
    await page.click("[data-copy] >> nth=0");
    assert.equal(await page.evaluate(() => window.copied), install);
    await page.evaluate(() => { navigator.clipboard.writeText = async () => { throw Error("blocked"); }; });
    await page.click("[data-copy] >> nth=0");
    assert.equal(await page.evaluate(() => getSelection().toString()), install);
    await page.click("[data-event=github] >> nth=0");
    const expected = ["normal", "hidden"].includes(mode) ? ["view", "switch", "run", "install", "github"] : [];
    assert.deepEqual(await page.evaluate(() => window.sent), expected.map((name) => ["/_events/" + name, {
      method: "POST", headers: { "X-Site-Event": "1" }, keepalive: true,
      credentials: "omit", referrerPolicy: "no-referrer", redirect: "error",
    }]));
    await page.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    const browser = await engine.launch();
    try {
      if (engine === chromium) {
        await desktop(browser);
        await changelog(browser);
        if (!live) await privacy(browser), await plain(browser);
      }
      await touch(browser);
    } finally { await browser.close(); }
    assert.deepEqual(errors, []);
    console.log(engine.name(), live ? "live" : "local", "passed");
  }
})().catch((e) => { console.error(e); process.exitCode = 1; });
