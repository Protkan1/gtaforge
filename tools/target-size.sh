#!/bin/sh
# Warns when the Rust build folder grows past a limit (default 25 GB) and,
# with --clean, removes the old build outputs (`target/debug/build`,
# `target/debug/incremental`, stray target folders); the next build makes
# what it needs again. Never touches anything outside `target/`.
# Usage: sh tools/target-size.sh [--clean] [limit-in-GB]
set -eu
cd "$(dirname "$0")/.."
clean=0
if [ "${1:-}" = "--clean" ]; then clean=1; shift; fi
limit=${1:-25}
[ -d target ] || { echo "target-size: no target folder"; exit 0; }
kb=$(du -sk target | cut -f1)
gb=$((kb / 1024 / 1024))
if [ "$gb" -lt "$limit" ] && [ "$clean" -eq 0 ]; then
  echo "target-size: ${gb} GB (limit ${limit} GB), ok"
  exit 0
fi
if [ "$clean" -eq 1 ]; then
  rm -rf target/debug/build target/debug/incremental target/check target/check2
  echo "target-size: cleaned, now $(du -sh target | cut -f1)"
else
  echo "target-size: WARNING ${gb} GB > ${limit} GB; run: sh tools/target-size.sh --clean"
fi
