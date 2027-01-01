// What the demo shows, as HTML strings. The build uses the same functions for the first screen,
// so the page also makes sense without JavaScript.
export const escape = (text) =>
  text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

export const recorded = (script, on) => script.states[on.map(Number).join("")];

/** Critical danger needs a typed word. */
export const needsWord = (state) => state.filled > 4;

/** The two answers stand after the last permission. */
export const places = (script, on) => script.rows.length + (needsWord(recorded(script, on)) ? 0 : 2);

/** Switches as they start for a script from GitHub: optional access is off. The cursor starts on "Don’t run". */
export function start(script) {
  const on = script.rows.map((row) => !row.optional);
  const optional = Math.max(0, script.rows.findIndex((row) => row.optional));
  return { on, at: needsWord(recorded(script, on)) ? optional : script.rows.length };
}

const tone = (state) => (state.filled > 3 ? "danger" : state.filled === 3 ? "caution" : "action");

export const colored = (output) =>
  output.map(([kind, text]) => (kind ? `<span class="${kind}">${escape(text)}</span>` : escape(text))).join("");

export function doors(script, on) {
  return script.rows
    .map(
      (row, i) => `<button type="button" class="door" role="switch" aria-checked="${on[i]}" data-row="${i}">
      <svg viewBox="0 0 96 150" aria-hidden="true">
        <path class="floor" d="M22 134h52l14 16H2z"/>
        <path class="frame" d="M12 0h72a4 4 0 0 1 4 4v130H8V4a4 4 0 0 1 4-4z"/>
        <path class="inside" d="M18 11h60v123H18z"/>
        <g class="shut"><path class="leaf" d="M21 14h54v120H21z"/><circle cx="66" cy="78" r="5" fill="#10151c"/></g>
        <g class="ajar"><path class="edge" d="M44 22l4-2v128l-4 1z"/><path class="leaf" d="M48 20l30-9v123l-30 14z"/><circle cx="55" cy="84" r="4.5" fill="#10151c"/></g>
      </svg>
      <span>${escape(row.action)}<small>${escape(row.scope.replaceAll('"', ""))}</small></span></button>`,
    )
    .join("");
}

/** Two columns wide, as in the terminal. The words beside it say the same. */
const icon = (sign) => `<span class="icon" aria-hidden="true">${sign}</span>`;

/** How dangerous one permission is on its own, as the color of its action. */
const alone = (script, i) => tone(recorded(script, script.rows.map((_, row) => row === i)));

/** `done` is "run" or "cancel" after an answer. */
export function prompt(script, on, at, done = "") {
  const state = recorded(script, on);
  const rows = script.rows
    .map(
      (row, i) => `<div class="row${i === at && !done ? " at" : ""}" data-row="${i}"><span class="cur action" aria-hidden="true">›</span><span class="on ${on[i] ? "action" : "detail"}">${on[i] ? "● on" : "○ off"}</span><span class="what ${on[i] ? alone(script, i).replace("action", "") : "detail"}">${icon(row.icon)}${escape(row.action)}</span><span>${escape(row.scope)}${row.optional ? `${row.scope ? "  " : ""}<span class="badge detail">optional</span>` : ""}</span><span class="detail">${escape(row.place)}</span><span class="why detail">Author “${escape(row.reason)}”</span></div>`,
    )
    .join("");
  const meter = `<span class="${tone(state)}" aria-hidden="true">${"■".repeat(state.filled)}<span class="detail">${"□".repeat(5 - state.filled)}</span></span>`;
  const verdict = `<div class="verdict" id="verdict">${meter}<span><span class="badge ${tone(state)}">${state.level}</span></span><span>${escape(state.reason)}</span><b class="w">${icon("💥")}Worst case</b><span>${escape(state.worst)}</span>${state.cannot ? `<span class="w action">${icon("🔒")}It can’t</span><span>${escape(state.cannot)}</span>` : ""}</div>`;
  const answers = needsWord(state)
    ? ""
    : [["🛑", "Don’t run", "action"], ["✅", "Run", tone(state) === "danger" ? "danger" : "action"]]
        .map(([sign, answer, color], i) => {
          const here = at === script.rows.length + i;
          return `<div class="row answer${here ? " at" : ""}" data-answer="${i}"><span class="cur action" aria-hidden="true">›</span><span>${icon(sign)}<span class="${here ? `badge ${color}` : "badge"}">${answer}</span></span></div>`;
        })
        .join("");
  const key = (name, does) => `<span><span class="action">${name}</span> ${does}</span>`;
  const keys = `<div class="keys">${key("↑↓", "move")}${key("Space", "on or off")}${needsWord(state) ? "" : key("Enter", "choose")}${state.filled > 3 ? "" : key("y", "run")}</div>`;
  const end = { run: `<pre class="out" tabindex="0" aria-label="Output">${colored(state.output)}</pre>`, cancel: '<p class="out">Not run.</p>' };
  return `<div class="name">${icon("🧳")}<b>besuch</b>  <b>${script.file}</b></div>${rows}${verdict}${end[done] ?? answers + keys}`;
}
