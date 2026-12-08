#!/bin/sh
# The whole check of the adapter in the current folder. An adapter runs this as
# `sh adapter.sh check`. CONVERTER, where set, is a checkout of this repository to build on in
# place of the commit the adapter's Cargo.toml names; nothing is left behind, so the next run
# without it builds on the named commit again.
set -eu
here=$(dirname "$0")
LOCKED=--locked
set --
if [ -n "${CONVERTER-}" ]; then
  LOCKED=
  set -- --config "patch.'https://github.com/the-cascade-protocol/cascade-bridge-rs'.cascade-convert.path='$CONVERTER'"
fi
export LOCKED

cargo fmt --all --check
# The patch is given after the subcommand: cargo does not pass what stands before it to clippy.
cargo clippy "$@" $LOCKED --all-targets -- -D warnings
cargo test "$@" $LOCKED
sh "$here/build.sh" --fast
if [ -f tests/package.json ]; then
  (cd tests && npm ci --ignore-scripts --no-audit --no-fund)
fi
node --test tests/*.test.mjs

# The adapter's native program and its module give one graph for one document: the first of
# the adapter's test documents.
document=$(ls tests/*.json tests/*.xml 2>/dev/null | grep -v 'tests/package' | head -n 1)
program=$(sed -n 's/^name = "\(.*\)"$/\1/p' crates/cli/Cargo.toml | head -n 1)
native=$(mktemp)
trap 'rm -f "$native"' EXIT
cargo run "$@" $LOCKED --quiet -p "$program" -- . "$document" --out "$native"
node "$here/agree.mjs" "$document" "$native"
