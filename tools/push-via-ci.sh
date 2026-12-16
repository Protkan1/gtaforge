#!/bin/sh
# Pushes the current commit to main only after CI passed on it
# (CLAUDE.md rule 7). Run the privacy check (rule 9) first; the owner
# approves the push.
#   sh tools/push-via-ci.sh <topic> [--full] [--bg] [--no-ci]
# 1. tools/check-before-push.sh (blocks on any failure; --full: tests 3x);
# 2. pushes HEAD to the branch ci/check and waits for its CI run;
# 3. green: pushes the same commit to main (fast-forward only) and deletes
#    ci/check; red: stops, main is not touched, the branch stays for a look.
# Docs-only changes (every changed file under docs/ or a *.md file, the
# CI's paths-ignore) skip 2.: CI does not run for them, main moves at once.
# --bg: after the branch push, waits for CI in the background; the result
# goes to .git/push-via-ci-<topic>.log (last line "push: done" or an error).
# --no-ci: only when the Actions minutes are used up (CLAUDE.md rule 7):
# after a clean local check, main moves at once without a CI run; the
# commits must say "CI'sız, yerel kontrol temiz" and get one CI run together
# once the minutes come back.
# Nothing local is switched: the commit is pushed from wherever it is.
cd "$(git rev-parse --show-toplevel)" || exit 1
topic=""
full=""
bg=""
noci=""
for a in "$@"; do
  case "$a" in
    --full) full=--full ;;
    --bg) bg=1 ;;
    --no-ci) noci=1 ;;
    -*) echo "push: unknown option $a" >&2; exit 2 ;;
    *) topic=$a ;;
  esac
done
[ -n "$topic" ] || { echo "usage: sh tools/push-via-ci.sh <topic> [--full] [--bg] [--no-ci]" >&2; exit 2; }
# One fixed branch for every check: GitHub's caches belong to a branch name,
# and main no longer runs CI, so a fixed name lets each run reuse the last
# run's Rust cache (topics only name the log). Pushes go one at a time.
branch="ci/check"
sha=$(git rev-parse HEAD) || exit 1

sh tools/check-before-push.sh $full || exit 1
if [ -n "$noci" ]; then
  git fetch -q origin main || exit 1
  git merge-base --is-ancestor origin/main "$sha" ||
    { echo "push: HEAD does not contain origin/main; not a fast-forward" >&2; exit 1; }
  echo "push: --no-ci, local check clean; moving main without CI"
  git push origin "$sha:refs/heads/main" || exit 1
  echo "push: done ($sha on main, no CI)"
  exit 0
fi

git fetch -q origin main || exit 1
git merge-base --is-ancestor origin/main "$sha" ||
  { echo "push: HEAD does not contain origin/main; not a fast-forward" >&2; exit 1; }

# Docs only: the same paths .github/workflows/ci.yml ignores.
code=$(git diff --name-only "origin/main" "$sha" | grep -v -e '^docs/' -e '\.md$')
if [ -z "$code" ]; then
  echo "push: docs-only change; CI skips it, moving main"
  git push origin "$sha:refs/heads/main" || exit 1
  echo "push: done ($sha on main)"
  exit 0
fi

git push origin "+$sha:refs/heads/$branch" || exit 1

wait_ci() {
echo "push: waiting for CI on $branch ($sha)"
run=""
n=0
while [ -z "$run" ] && [ "$n" -lt 120 ]; do
  sleep 5
  run=$(gh run list --branch "$branch" --commit "$sha" --workflow CI --json databaseId --jq '.[0].databaseId')
  n=$((n + 1))
done
[ -n "$run" ] || { echo "push: no CI run appeared for $branch" >&2; exit 1; }
if ! gh run watch "$run" --exit-status --interval 10 > /dev/null; then
  echo "push: CI failed on $branch (run $run); main not changed" >&2
  gh run view "$run" --log-failed | tail -40 >&2
  exit 1
fi
echo "push: CI green on $branch; moving main"
git push origin "$sha:refs/heads/main" || exit 1
git push -q origin --delete "$branch" || echo "push: could not delete $branch" >&2
git fetch -q origin main
echo "push: done ($sha on main)"
}

if [ -n "$bg" ]; then
  log="$(git rev-parse --git-dir)/push-via-ci-$topic.log"
  (wait_ci > "$log" 2>&1) &
  echo "push: CI is checked in the background; result in $log"
  exit 0
fi
wait_ci
