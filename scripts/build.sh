#!/bin/sh
# Build the release command into dist/, with the app runner inside it.
# Linux builds are static and use musl, because looking up names in a static glibc program
# can crash.
set -eu

cd "$(dirname "$0")/.."
case "$(uname -s)" in
  Linux) default=$(uname -m)-unknown-linux-musl ;;
  Darwin) default=$(uname -m | sed 's/arm64/aarch64/')-apple-darwin ;;
  *) echo "unsupported system" >&2; exit 2 ;;
esac
target=${1:-$default}
case "$target" in
  *-musl)
    # The C part of `ring` compiles with either compiler. Without musl-gcc, use the system's.
    command -v musl-gcc >/dev/null 2>&1 || export CC="${CC:-cc}"
    ;;
esac

out="${CARGO_TARGET_DIR:-target}/$target/release"
rm -f dist/besuch
mkdir -p dist
cargo build --locked --release --target "$target" --bin besuch-runner
cp "$out/besuch-runner" dist/runner
RUNNER="$PWD/dist/runner" cargo build --locked --release --target "$target" --bin besuch
cp "$out/besuch" dist/besuch
rm dist/runner
ls -l dist/besuch
