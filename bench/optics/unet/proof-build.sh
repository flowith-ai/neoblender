#!/usr/bin/env bash
# The measured build includes the exact bundled weight file. No npm publication.
set -euo pipefail
cd "$(dirname "$0")"
"${CC:-clang}" --target=wasm32-unknown-unknown -std=c2x -O3 -msimd128 \
    -fno-fast-math -ffp-contract=off -ffreestanding -fno-builtin \
    -Wall -Wextra -Werror -nostdlib -c proof.c -o proof.o
lld="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin/rust-lld"
link=("$lld" -flavor wasm)
if [[ -n "${WASM_LD:-}" ]]; then link=("$WASM_LD"); fi
"${link[@]}" --no-entry --export-memory --strip-all \
    -z stack-size=262144 --no-growable-memory proof.o -o proof.wasm
shasum -a 256 proof.wasm
