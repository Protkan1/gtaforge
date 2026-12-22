#!/bin/sh
# Run before every push: what is pushed must be what was checked, the way
# CI checks it.
#   sh tools/check-before-push.sh          (tests once)
#   sh tools/check-before-push.sh --full   (tests three times, see 3.)
#   CHECK_RUNS=n sh tools/check-before-push.sh   (tests n times)
# Used by tools/push-via-ci.sh; can also be .git/hooks/pre-push.
#
# 1. No uncommitted change to a tracked file, no untracked source file
#    (otherwise the working tree builds but the pushed commit does not;
#    this broke CI once, M3 3.4).
# 2. The CI's commands with its flags (.github/workflows/ci.yml): rustfmt,
#    clippy, cargo test, and the frontend checks.
# 3. Like CI: TEMP/TMP is a short 8.3 path (CI's is C:\Users\RUNNER~1\…;
#    a test broke on that once, a49b0bf). With --full the tests run three
#    times (a crash that came about one run in four, 2026-12-05,
#    in the RAR library used then); by default once (owner, 2026-12-12).
#    Any failure blocks the push.
cd "$(git rev-parse --show-toplevel)" || exit 1
fail() { echo "check: $*" >&2; exit 1; }
default_runs=1
[ "$1" = "--full" ] && default_runs=3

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

# Build folder size: a warning only, never blocks (owner 2026-12-17).
sh tools/target-size.sh || true
cargo fmt --all --check || fail "cargo fmt --all --check failed"
cargo clippy -p gtaforge-desktop --all-targets --features updater -- -D warnings ||
  fail "clippy with the updater failed"
cargo clippy --workspace --all-targets -- -D warnings || fail "clippy failed"

# A TEMP folder whose 8.3 short name differs from its long name.
long="$(cygpath -u "${TEMP:-/tmp}")/gtaforge-check-long-temp-name"
rm -rf "$long" && mkdir -p "$long" || fail "cannot create $long"
bat="$long.bat"
printf '@echo off\r\nfor %%%%I in ("%%~1") do echo %%%%~sI\r\n' > "$bat"
short=$(cmd //c "$(cygpath -w "$bat")" "$(cygpath -w "$long")" | tr -d '\r')
rm -f "$bat"
case "$short" in
  *~*) ;;
  *) fail "no 8.3 short name for the test TEMP folder (8.3 names off on this disk?): $short" ;;
esac
echo "check: TEMP for the tests = short 8.3 path"

runs=${CHECK_RUNS:-$default_runs}
i=1
while [ "$i" -le "$runs" ]; do
  echo "check: cargo test --workspace, run $i of $runs"
  TEMP="$short" TMP="$short" cargo test --workspace || fail "cargo test failed in run $i of $runs"
  i=$((i + 1))
done
rm -rf "$long"

(
  cd apps/desktop || exit 1
  [ -d node_modules ] || npm ci || exit 1
  npm run typecheck && npm run lint && npm run format:check && npm test
) || fail "frontend checks failed"

echo "check: ok"
