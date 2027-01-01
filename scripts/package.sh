#!/bin/sh
# Put the programs in dist/ into a release archive and try the result.
set -eu

target=${1:?usage: package.sh TARGET}
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
test "$(dist/besuch --version)" = "besuch $version"
if [ "${GITHUB_REF_TYPE:-}" = tag ] && [ "$GITHUB_REF_NAME" != "v$version" ]; then
  echo "tag $GITHUB_REF_NAME does not match version $version" >&2
  exit 1
fi

archive="besuch-$version-$target.tar.gz"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT HUP INT TERM
cp dist/besuch dist/besuch-window LICENSE THIRD_PARTY_LICENSES.txt README.md "$stage/"
cp -R examples "$stage/examples"
tar -czf "dist/$archive" -C "$stage" besuch besuch-window LICENSE THIRD_PARTY_LICENSES.txt README.md examples

# Use only the packed files, away from the source.
mkdir "$stage/try"
tar -xzf "dist/$archive" -C "$stage/try"
cd "$stage/try"
export XDG_DATA_HOME="$stage/data"
./besuch show examples/report.mr | grep -q 'Read files'
./besuch run --accept low --block 'exec git' examples/report.mr LICENSE | grep -q 'LICENSE'
./besuch build --block 'exec git' -o report examples/report.mr
rm -r examples
./report LICENSE | grep -q 'Largest file'
# No question on its input is no error. This only shows that the program starts.
./besuch-window ask </dev/null
echo "Verified $archive"
