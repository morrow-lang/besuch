// Prints the GitHub release notes for the version in Cargo.toml.
import releases from "./changelog.mjs";
import { check, notes } from "./changelog-page.mjs";
import { version } from "./version.mjs";

check(releases, version);
console.log(notes(releases[0]));
