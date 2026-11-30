#!/bin/sh
# Run before every push: what is pushed must be what was checked.
#   sh tools/check-before-push.sh
# (Can also be used as .git/hooks/pre-push.)
# 1. No uncommitted change to a tracked file, no untracked source file
#    (otherwise the working tree builds but the pushed commit does not;
#    this broke CI once, M3 3.4).
# 2. The CI's Rust format and lint commands, exactly as in ci.yml.
cd "$(git rev-parse --show-toplevel)" || exit 1
if ! git diff --quiet || ! git diff --cached --quiet; then
  echo "check: tracked files have uncommitted changes; commit them first:" >&2
  git status --short --untracked-files=no >&2
  exit 1
fi
untracked=$(git ls-files --others --exclude-standard -- crates apps/desktop/src apps/desktop/src-tauri/src data .github tools)
if [ -n "$untracked" ]; then
  echo "check: untracked source files (add or ignore them):" >&2
  echo "$untracked" >&2
  exit 1
fi
cargo fmt --all --check || { echo "check: cargo fmt --all --check failed" >&2; exit 1; }
cargo clippy --workspace --all-targets -- -D warnings || { echo "check: clippy failed" >&2; exit 1; }
echo "check: ok"
