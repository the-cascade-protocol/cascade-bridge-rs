#!/bin/sh
# Builds the converter for JavaScript into crates/convert-wasm/dist: the module, its JavaScript
# and its type declarations. Not an npm package.
#
# wasm-bindgen and wasm-opt are the ones package/build.sh installs under the target directory;
# run that once first, or name them in WASM_BINDGEN and WASM_OPT.
set -eu
cd "$(dirname "$0")/../.."
target="${CARGO_TARGET_DIR:-target}"
version=$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)
bindgen="${WASM_BINDGEN:-$target/wasm-bindgen-$version/bin/wasm-bindgen}"
opt="${WASM_OPT:-$target/binaryen-version_133/bin/wasm-opt}"
for tool in "$bindgen" "$opt"; do
  [ -x "$tool" ] || { echo "build: no $tool; run sh package/build.sh first" >&2; exit 1; }
done

cargo build --profile wasm --locked -p cascade-convert-wasm --target wasm32-unknown-unknown
dist=crates/convert-wasm/dist
mkdir -p "$dist"
"$bindgen" --target web --out-name cascade_convert --out-dir "$dist" \
  "$target/wasm32-unknown-unknown/wasm/cascade_convert_wasm.wasm"
"$opt" -O3 --strip-debug --strip-producers \
  --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals \
  --enable-reference-types --enable-multivalue \
  "$dist/cascade_convert_bg.wasm" -o "$dist/cascade_convert_bg.wasm"
