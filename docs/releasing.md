# Releasing Besuch

A pushed version tag builds and publishes the release. The packages follow it.

1. Raise `version` in `Cargo.toml` and run `cargo check` so that `Cargo.lock` follows.
2. Add an entry at the top of [`website/changelog.mjs`](../website/changelog.mjs). The website and the GitHub release notes both use it, and the build fails without it.
3. If anything on screen changed, run `mise run dist` and `node website/record.mjs` to record the demo again.
4. Run `mise run check`, `mise run site` and `mise run ci`, then commit and push.
5. When CI is green, start the Release workflow by hand on GitHub. It builds all archives without publishing them.
6. Tag the same commit: `git tag v1.2.3 && git push origin v1.2.3`. The workflow checks that the tag, `Cargo.toml` and the changelog agree.
7. Publish the website as described in [website/README.md](../website/README.md).

## Packages

- [homebrew-tap](https://github.com/niklas-heer/homebrew-tap) looks for a new release every hour and opens a pull request. To do it at once, run its Besuch workflow.
- [arch-repo](https://github.com/niklas-heer/arch-repo) does the same for Omarchy and Arch Linux through its update workflow. The merge signs and uploads the package.
- Nix users build the `main` branch or a tag through [`flake.nix`](../flake.nix). Nothing needs publishing.

Install from both package sources after a release and run `besuch --version`.

## What the archives contain

Each archive has the command, the program for its windows, the licenses, the README and the examples. On Linux, the command is static. `besuch-window` uses the system's glibc, because it loads the display libraries. Packages must put both programs into the same folder. The app runner is built first and embedded in the command, so `besuch build` works without other files.
