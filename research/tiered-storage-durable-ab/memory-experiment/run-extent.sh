#!/bin/sh
# Builds the extent-table stand-in and measures it at 1M to 60M extents, 8- and 12-byte slots.
#
#   memory-experiment/run-extent.sh > raw/extent-table.jsonl
#
# Linux only (it reads /proc/self/status). Needs cargo; the crate has no dependencies.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
TARGET=$(mktemp -d)
CARGO_TARGET_DIR=$TARGET cargo build --release --offline -q --manifest-path "$HERE/extent-table/Cargo.toml"
for layout in chunked vec; do for e in 8 12; do for n in 1000000 10000000 25000000 50000000 60000000; do
  "$TARGET/release/extent-table" $layout $e $n
done; done; done
rm -rf "$TARGET"
