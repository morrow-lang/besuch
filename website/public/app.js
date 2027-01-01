import { doors, needsWord, places, prompt, recorded, start } from "./demo.js";

const el = (id) => document.getElementById(id);
const sent = new Set();
function count(action) {
  if (location.origin !== "https://besuch.nheer.io" || navigator.doNotTrack === "1" ||
      navigator.globalPrivacyControl || navigator.webdriver || sent.has(action)) return;
  sent.add(action);
  fetch("/_events/" + action, {
    method: "POST", headers: { "X-Site-Event": "1" }, keepalive: true,
    credentials: "omit", referrerPolicy: "no-referrer", redirect: "error",
  }).catch(() => {});
}
function visible() {
  if (document.visibilityState !== "visible") return;
  count("view");
  document.removeEventListener("visibilitychange", visible);
}
document.addEventListener("visibilitychange", visible);
visible();
for (const link of document.querySelectorAll("[data-event]"))
  link.addEventListener("click", () => count(link.dataset.event));

for (const button of document.querySelectorAll("[data-copy]")) {
  button.hidden = false;
  button.addEventListener("click", async () => {
    const code = button.previousElementSibling;
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = "Copied";
      setTimeout(() => (button.textContent = "Copy"), 2000);
      count("install");
    } catch {
      getSelection().selectAllChildren(code);
    }
  });
}

const scripts = await (await fetch("/demo.json")).json();
let script = scripts[0];
let { on, at } = start(script);
let done = "";

function draw() {
  const state = recorded(script, on);
  el("screen").innerHTML = prompt(script, on, at, done);
  for (const door of el("doors").children) {
    door.setAttribute("aria-checked", on[door.dataset.row]);
    door.disabled = Boolean(done);
  }
  el("run").hidden = Boolean(done) || needsWord(state);
  el("confirm").hidden = Boolean(done) || !needsWord(state);
  el("again").hidden = !done;
}
function choose(name) {
  script = scripts.find((s) => s.name === name);
  ({ on, at } = start(script));
  done = "";
  el("word").value = "";
  el("doors").innerHTML = doors(script, on);
  for (const tab of document.querySelectorAll("[data-script]"))
    tab.setAttribute("aria-pressed", tab.dataset.script === name);
  draw();
}
function toggle(i) {
  if (done) return;
  on[i] = !on[i];
  at = i;
  el("word").value = "";
  draw();
  const state = recorded(script, on);
  el("say").textContent = `Danger: ${state.level}. ${state.reason}`;
  count("switch");
}
function cancel() {
  done = "cancel";
  draw();
  el("say").textContent = "Not run.";
  el("again").focus({ preventScroll: true });
}
function run() {
  done = "run";
  draw();
  el("say").textContent = "The script ran. Its output is below the question.";
  el("again").focus({ preventScroll: true });
  count("run");
}
el("doors").addEventListener("click", (event) => {
  const door = event.target.closest("[data-row]");
  if (door) toggle(Number(door.dataset.row));
});
el("screen").addEventListener("click", (event) => {
  const row = event.target.closest(".row");
  if (row?.dataset.answer) return row.dataset.answer === "1" ? run() : cancel();
  if (row) toggle(Number(row.dataset.row));
});
el("screen").addEventListener("keydown", (event) => {
  if (event.target !== el("screen") || event.ctrlKey || event.metaKey || event.altKey || done) return;
  const move = { ArrowUp: -1, ArrowDown: 1 }[event.key];
  if (move) {
    at = Math.min(places(script, on) - 1, Math.max(0, at + move));
    draw();
  } else if (event.key === " ") {
    if (at < script.rows.length) toggle(at);
  } else if (event.key === "Enter") {
    if (at >= script.rows.length) at > script.rows.length ? run() : cancel();
  } else if (event.key === "y" && recorded(script, on).filled < 4) run();
  else if (event.key === "r" && needsWord(recorded(script, on))) el("word").focus();
  else return;
  // "r" goes on into the field that just received the focus.
  if (event.key !== "r") event.preventDefault();
});
el("run").addEventListener("click", run);
el("confirm").addEventListener("submit", (event) => {
  event.preventDefault();
  if (el("word").value === "run") return run();
  el("word").value = "";
  el("word").focus();
  el("say").textContent = "Type run to confirm.";
});
el("again").addEventListener("click", () => {
  choose(script.name);
  el("screen").focus({ preventScroll: true });
});
for (const tab of document.querySelectorAll("[data-script]"))
  tab.addEventListener("click", () => choose(tab.dataset.script));
draw();
