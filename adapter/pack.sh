#!/bin/sh
# Packs the built adapter in the current folder as a runtime takes it: the module in dist/ and
# the files it reads, in one folder, adapter/. An adapter runs this as
# `sh adapter.sh pack <adapter.tgz>`.
set -eu
out="${1:?usage: sh adapter.sh pack <adapter.tgz>}"
case "$out" in /* | [A-Za-z]:*) ;; *) out="$PWD/$out" ;; esac
for made in dist/adapter.js dist/adapter_bg.wasm; do
  [ -f "$made" ] || { echo "pack: no $made; run sh adapter.sh build" >&2; exit 1; }
done
# Staged under the folder's name, so no tar needs to rename what it packs.
staged=$(mktemp -d)
trap 'rm -rf "$staged"' EXIT
mkdir -p "$staged/adapter/dist" "$staged/adapter/vocab"
cp dist/adapter.js dist/adapter_bg.wasm dist/adapter.d.ts "$staged/adapter/dist/"
[ ! -f dist/built-from ] || cp dist/built-from "$staged/adapter/dist/"
cp vocab/*.ttl "$staged/adapter/vocab/"
cp -R tables schema LICENSE SOURCES.md "$staged/adapter/"
tar -czf "$out" -C "$staged" adapter
