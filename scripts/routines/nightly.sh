#!/bin/bash
set -euo pipefail

source_repo="${MAAT_NIGHTLY_SOURCE:-$(cd "$(dirname "$0")/../.." && pwd)}"
worktree="${MAAT_NIGHTLY_WORKTREE:-$HOME/Library/Caches/maat-nightly/worktree}"
export CARGO_TARGET_DIR="${MAAT_NIGHTLY_TARGET:-$HOME/Library/Caches/maat-nightly/target}"
export MAAT_LEDGER="${MAAT_LEDGER:-$HOME/Library/Application Support/maat/nightly/findings.json}"
routine="${MAAT_NIGHTLY_ROUTINE:-nightly}"

for dir in "$worktree" "$CARGO_TARGET_DIR"; do
  case "$dir" in
    /Volumes/*)
      volume="/Volumes/$(echo "${dir#/Volumes/}" | cut -d/ -f1)"
      if [ ! -d "$volume" ]; then
        echo "$(date -u +%FT%TZ) $volume is not mounted; skipping"
        exit 0
      fi
      ;;
  esac
done

echo "$(date -u +%FT%TZ) routine $routine starting"
git -C "$source_repo" fetch --quiet origin main
if [ -d "$worktree/.git" ] || [ -f "$worktree/.git" ]; then
  git -C "$worktree" checkout --quiet --detach origin/main
else
  mkdir -p "$(dirname "$worktree")"
  git -C "$source_repo" worktree add --quiet --detach "$worktree" origin/main
fi

cd "$worktree"
cargo build --quiet --locked -p maat-cli
pnpm --dir packages/maat-playwright install --frozen-lockfile --silent
status=0
"$CARGO_TARGET_DIR/debug/maat" routine run "$routine" --dispatch --skip-if-unchanged || status=$?
echo "$(date -u +%FT%TZ) routine $routine finished with exit code $status"
exit 0
