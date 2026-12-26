#!/usr/bin/env bash
# The checks to run here before a pull request, so the common failures cost
# minutes instead of a CI round trip.
#
#   scripts/pre-pr-check.sh --quick   the check before a PR and each push to one:
#                                     tests only the crates this branch changed
#   scripts/pre-pr-check.sh           everything a PR's Linux jobs check (slow;
#                                     not needed before a PR, CI runs it)
#   STRESS=gate scripts/pre-pr-check.sh --quick   adds that stress scenario
#   BALANCE=1 scripts/pre-pr-check.sh     runs the balance tournament too
#
# It stops at the first failure and prints the command to run again. What
# --quick leaves out, CI runs on the pull request: the other crates' tests, the
# stress scenarios, the Conquest soak and AI games, the benchmarks, the Windows
# jobs, the Linux smoke run and the oldest-Rust build. The Mac jobs run once
# the change is on main (.github/workflows/ci.yml). The slow runs (balance
# runs, match screenshots) run in batches: see .github/workflows/batch.yml.
#
# It does not set RUSTFLAGS=-D warnings as CI does (that would rebuild
# everything each time you switch back to a normal build); clippy gets
# `-D warnings` instead, which fails on the same warnings.
set -euo pipefail
# Read whole before running, so editing this file mid-run is safe.
{
cd "$(dirname "$0")/.."

quick=false
case "${1:-}" in
  --quick) quick=true ;;
  "") ;;
  *) sed -n '2,10p' "$0"; exit 2 ;;
esac

start=$SECONDS
step() {
  printf '\n\033[1m== %s (%ds)\033[0m\n' "$1" $((SECONDS - start))
}
run() {
  echo "+ $*"
  if ! "$@"; then
    printf '\n\033[31mFAILED:\033[0m %s\n' "$*"
    exit 1
  fi
}

# Linux builds need the ALSA headers (sound). Fresh cloud containers lack them.
if [ "$(uname)" = Linux ] && ! pkg-config --exists alsa 2>/dev/null; then
  if [ "$(id -u)" = 0 ] && command -v apt-get >/dev/null; then
    step "Installing the ALSA headers"
    (apt-get update -qq && apt-get install -y -qq libasound2-dev pkg-config valgrind) >/dev/null
  else
    echo "Install the ALSA headers first: sudo apt-get install -y libasound2-dev pkg-config"
    exit 1
  fi
fi

# A fresh container takes the compiled third-party crates from the shared
# build cache instead of building them (scripts/build-cache.sh).
scripts/build-cache.sh restore || echo "note: build cache not restored"

# What this branch changed since it left main (committed or not).
git fetch -q origin main 2>/dev/null || echo "note: could not fetch origin/main, using the copy already here"
if ! git rev-parse -q --verify origin/main >/dev/null; then
  echo "No origin/main here: fetch it first (git fetch origin main)."
  exit 1
fi
base=$(git merge-base origin/main HEAD)
changed=$( { git diff --name-only "$base"; git ls-files --others --exclude-standard; } | sort -u)

step "Format"
run cargo fmt --all --check

step "Rules numbers ahead of main"
run python3 scripts/rules-bump.py --check origin/main HEAD

step "Clippy"
run cargo clippy --workspace --all-targets -- -D warnings
run cargo clippy -p gc_game --features profile -- -D warnings
run cargo clippy -p gc_game --all-targets --features dev -- -D warnings

if grep -qE '^(assets|assets-src|tools/gc_artbake|tools/gc_scenebake|tools/gc_sfx|crates/gc_assets|crates/gc_audio)/' <<<"$changed"; then
  step "Packs match their manifests"
  run cargo run -q --release -p gc_scenebake -- --check
  run cargo run -q --release -p gc_artbake -- --detail --check
  run cargo run -q --release -p gc_artbake -- --terrain --check
  run cargo run -q --release -p gc_artbake -- --scenery-ultra --check
  run cargo run -q --release -p gc_artbake -- --detail-ultra --check
  run cargo run -q --release -p gc_sfx -- --check
else
  step "Packs: skipped (no art, sound or bake tool changes)"
fi

step "Art files (assets/art.list)"
run python3 scripts/art-files.py fetch

if $quick; then
  crates=$(grep -oE '^(crates|tools)/[^/]+/' <<<"$changed" | cut -d/ -f2 | sort -u \
    | while read -r c; do
        # (A tool with a workspace of its own is not one of the game's crates.)
        for toml in "crates/$c/Cargo.toml" "tools/$c/Cargo.toml"; do
          if [ -f "$toml" ] && ! grep -q '^\[workspace\]' "$toml"; then echo "$c"; fi
        done
      done || true)
  # The game's data files have no crate of their own: add the ones whose tests
  # read them (gc_bake: the rosters and tables; CI runs gc_game's).
  extra=""
  if grep -q '^data/' <<<"$changed"; then extra="gc_bake"; fi
  if grep -q '^data/ai/' <<<"$changed"; then extra="$extra gc_ai"; fi
  if grep -q '^data/maps/' <<<"$changed"; then extra="$extra gc_map"; fi
  crates=$(printf '%s\n' $crates $extra | sed '/^$/d' | sort -u)
  if [ -n "$crates" ]; then
    step "Tests of the changed crates: $(echo $crates)"
    run cargo test $(printf -- '-p %s ' $crates)
  else
    step "Tests: no crate changed"
  fi
else
  step "Tests (debug, the whole workspace; includes the clearance check)"
  run cargo test --workspace
  step "Data reload tests (dev feature)"
  run cargo test -p gc_game --bins --features dev sandbox
fi

# Release builds of the rules take minutes in a fresh container, so --quick
# leaves them out when the branch touches nothing they are built from (only
# drawing, sound, the app, docs or CI). CI runs them on every PR.
rules='^(crates/gc_(sim|fixed|map|match|replay|ai|data|assets|net|platform|type|ui)/|tools/gc_(mapcheck|bake)/|data/|replays/|assets/|Cargo\.|rust-toolchain)'
if ! $quick || grep -qE "$rules" <<<"$changed"; then
  step "Determinism in release mode"
  run cargo test --release -p gc_sim --test determinism
  step "Golden replays"
  run cargo run -q --release -p gc_replay -- verify replays
  step "Golden replays through a twin (the match on its own thread)"
  run cargo test --release -p gc_match twin
  step "Maps are valid and fair"
  run cargo run -q --release -p gc_mapcheck -- check
else
  step "Golden replays and maps: skipped (nothing they use changed)"
fi

if [ -n "${STRESS:-}" ] || ! $quick; then
  step "Stress scenarios${STRESS:+: $STRESS}"
  run cargo test --release -p gc_game stress_suite -- --ignored --nocapture
fi

if ! $quick; then
  step "Warlord battles play out the same every time"
  run cargo test --release -p gc_ai --test versus a_warlord_battle_plays_out_the_same_every_time
  step "Conquest soak"
  run cargo test --release -p gc_game conquest_soak -- --ignored --nocapture
  step "Conquest AI games in release mode"
  run cargo test --release -p gc_game ai_only -- --ignored
  step "Benchmark budgets (times only warn here: this machine is not CI's)"
  run cargo run -q --release -p gc_bench -- --warn-on-time
  run cargo run -q --release -p gc_bench -- --scenario conquest-6p --warn-on-time
  if command -v valgrind >/dev/null; then
    step "Benchmark instruction counts"
    run python3 scripts/bench-gate.py
  else
    step "Benchmark instruction counts: skipped (valgrind not installed; CI runs it)"
  fi
fi

# The balance tournament (about 15 minutes), which a PR changing a file in
# scripts/balance-paths runs in CI (.github/workflows/balance-gate.yml).
# While the gate only reports (main is outside the band), it runs here only
# with BALANCE=1, and fails on a pair outside the band with BALANCE_STRICT=1.
if [ "${BALANCE:-}" = 1 ]; then
  step "Balance tournament"
  run cargo test --release -p gc_game balance_tournament -- --ignored --nocapture
elif ! $quick && grep -qE -f <(grep -vE '^(#|\s*$)' scripts/balance-paths) <<<"$changed"; then
  step "Balance tournament: skipped (report only for now; BALANCE=1 runs it, CI runs it on the PR)"
fi

# Quick runs save too, or nothing would after a Cargo.lock change. (It does
# nothing when this key already has a cache.)
scripts/build-cache.sh save || echo "note: build cache not saved"

printf '\n\033[32mAll pre-PR checks passed\033[0m in %dm%02ds%s.\n' \
  $(((SECONDS - start) / 60)) $(((SECONDS - start) % 60)) "$($quick && echo ' (quick: CI runs the rest)')"
exit
}
