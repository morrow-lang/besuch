# The Besuch website

[besuch.nheer.io](https://besuch.nheer.io) shows the permission prompt for three sample scripts. The browser runs no script. Every rating and every output was recorded with the real command, once for each combination of switches.

- [`demo/`](demo) has the sample scripts, and `demo.json` the recordings.
- [`changelog.mjs`](changelog.mjs) lists the releases. The [changelog page](https://besuch.nheer.io/changelog) and the GitHub release notes come from it.
- [`public/demo.js`](public/demo.js) draws the prompt. The build uses it too, so the first question is readable without JavaScript.

## Build and test

Run these from the repository root with Node.js 24. The build writes static files to `website/dist`, which Git ignores. Only the browser tests need extra packages.

```sh
mise run site
npm install --prefix website --no-save --package-lock=false playwright@1.63.0 axe-core@4.10.3
website/node_modules/.bin/playwright install chromium webkit
node website/browser.test.cjs
```

If WebKit does not start on your system, run the last command in Playwright's container:

```sh
podman run --rm --network=host -v "$PWD:$PWD" -w "$PWD" mcr.microsoft.com/playwright:v1.63.0-noble node website/browser.test.cjs
```

After a change to the prompt, the rating or a sample script, record the demo again. `--check` only compares.

```sh
mise run dist
node website/record.mjs
```

## Daily counts

The site sends an empty POST to its own Worker for these actions, at most once per page load. The Worker passes only the name of the action to a private service. The demo works if counting fails. Local previews, automation, Do Not Track and Global Privacy Control skip counting.

| Action | When it counts |
| --- | --- |
| `view` | The page becomes visible |
| `switch` | A visitor switches a permission |
| `run` | A visitor runs a script in the demo |
| `install` | An install command is copied or the download link is opened |
| `github` | A visitor opens the repository |

## Publish

The private service needs a `BesuchMetrics` entrypoint that accepts these five actions. Sign in to Wrangler for the account that owns the domain and set `COUNTER_SERVICE` to the name of that service.

```sh
node website/deploy.mjs --dry-run
node website/deploy.mjs
node website/browser.test.cjs --live
```

The last command checks the live site without sending counts. To roll back, restore the previous deployment of the `besuch` Worker in Cloudflare.
