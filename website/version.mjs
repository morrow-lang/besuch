import { readFileSync } from "node:fs";

export const version = readFileSync(new URL("../Cargo.toml", import.meta.url), "utf8")
  .match(/^version = "(\d+\.\d+\.\d+)"$/m)?.[1];
if (!version) throw Error("Cargo.toml has no version");
