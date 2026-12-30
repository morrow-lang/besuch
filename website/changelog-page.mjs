// Turns changelog.mjs into the page at /changelog and into release notes. A mistake in the list
// stops the build, so a release cannot ship without its entry.
import { escape } from "./public/demo.js";

const REPO = "https://github.com/morrow-lang/besuch";
const KINDS = { before: "Before you update", new: "New", changed: "Changed", fixed: "Fixed", security: "Security" };
const FIELDS = ["version", "date", "title", ...Object.keys(KINDS)];

/** Plain text with `code` and [links](https://...) as HTML. Throws on anything unclosed. */
export function inline(text) {
  const token = /`([^`]+)`|\[([^`[\]]+)\]\((https:\/\/[^\s()]+)\)|([`[\]])|[^`[\]]+/g;
  return text.replace(token, (all, code, label, url, stray) => {
    if (stray) throw Error(`unbalanced ${stray} in "${text}"`);
    if (code) return `<code>${escape(code)}</code>`;
    return url ? `<a href="${escape(url)}">${escape(label)}</a>` : escape(all);
  });
}

const number = (version) => version.split(".").reduce((sum, part) => sum * 1000 + Number(part), 0);

export function check(releases, version) {
  for (const [i, release] of releases.entries()) {
    const fail = (problem) => {
      throw Error(`website/changelog.mjs, ${release.version}: ${problem}`);
    };
    if (!/^\d+\.\d+\.\d+$/.test(release.version)) fail("the version must look like 1.2.3");
    if (new Date(release.date + "T00:00:00Z").toJSON()?.slice(0, 10) !== release.date) fail("the date is wrong");
    for (const field of Object.keys(release)) if (!FIELDS.includes(field)) fail(`unknown field "${field}"`);
    const lines = Object.keys(KINDS).flatMap((kind) => release[kind] ?? []);
    if (!lines.length) fail("it lists no changes");
    for (const line of [release.title, ...lines]) if (!line?.trim() || !inline(line)) fail("a line is empty");
    if (i && number(releases[i - 1].version) <= number(release.version)) fail("it must be older than the entry above it");
  }
  if (releases[0]?.version !== version)
    throw Error(`website/changelog.mjs needs an entry for ${version} at the top`);
}

const groups = (release) => Object.entries(KINDS).filter(([kind]) => release[kind]);

export const articles = (releases) =>
  releases
    .map(
      (release) => `
  <article id="v${release.version}">
    <div><h2><a href="#v${release.version}">${release.version}</a></h2><time datetime="${release.date}">${release.date}</time></div>
    <div class="body"><p>${inline(release.title)}</p>${groups(release)
      .map(([kind, name]) => `<h3>${name}</h3><ul>${release[kind].map((line) => `<li>${inline(line)}</li>`).join("")}</ul>`)
      .join("")}<p><a href="${REPO}/releases/tag/v${release.version}">Downloads for ${release.version}</a></p></div>
  </article>`,
    )
    .join("");

/** Release notes for GitHub. */
export const notes = (release) =>
  `${release.title}\n\n${groups(release)
    .map(([kind, name]) => `## ${name}\n\n${release[kind].map((line) => `- ${line}`).join("\n")}`)
    .join("\n\n")}\n\n## Install\n\n\`\`\`sh\nbrew install niklas-heer/tap/besuch\n\`\`\`\n\nOther ways are on [besuch.nheer.io](https://besuch.nheer.io/#install).`;
