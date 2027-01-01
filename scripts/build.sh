#!/bin/sh
# Build the release programs into dist/: the command with the app runner inside it, and the
# program for its windows.
# On Linux, the command is static and uses musl, because looking up names in a static glibc
# program can crash. The window loads the display libraries of the system, which a static program
# cannot, so it uses the system's glibc.
set -eu

cd "$(dirname "$0")/.."
case "$(uname -s)" in
  Linux) default=$(uname -m)-unknown-linux-musl ;;
  Darwin) default=$(uname -m | sed 's/arm64/aarch64/')-apple-darwin ;;
  *) echo "unsupported system" >&2; exit 2 ;;
esac
target=${1:-$default}
window=$(echo "$target" | sed 's/-musl$/-gnu/')

built="${CARGO_TARGET_DIR:-target}"
rm -f dist/besuch dist/besuch-window
mkdir -p dist
cargo build --locked --release --target "$window" --package besuch-window
cp "$built/$window/release/besuch-window" dist/besuch-window
case "$target" in
  *-musl)
    # The C part of `ring` compiles with either compiler. Without musl-gcc, use the system's.
    command -v musl-gcc >/dev/null 2>&1 || export CC="${CC:-cc}"
    ;;
esac
out="$built/$target/release"
cargo build --locked --release --target "$target" --bin besuch-runner
cp "$out/besuch-runner" dist/runner
RUNNER="$PWD/dist/runner" cargo build --locked --release --target "$target" --bin besuch
cp "$out/besuch" dist/besuch
rm dist/runner
ls -l dist/besuch dist/besuch-window
