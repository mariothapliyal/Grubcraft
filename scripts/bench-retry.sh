#!/usr/bin/env bash
# Runs gc_bench with the given arguments and, if it fails, up to two more
# times: a step passes when any of three runs passes (docs/12-performance.md).
#
# The wall-clock p99 budget is the one gc_bench check a busy shared runner
# can fail on code that did not change, so gc_bench fails it only when more
# than a quarter over (a slow runner timed the drill at 2,084 to 2,090 us
# against the 2,000 us budget in all three runs, 2026-12-26). Heap, allocation
# and route-wait budgets do not depend on the machine, so they fail all three
# runs and the step still fails.
# A big slowdown puts every run over that, and the instruction-count
# gate (scripts/bench-gate.py) is the guard for small ones.
#
#     scripts/bench-retry.sh [gc_bench arguments]
set -u
tries=3
for try in $(seq 1 "$tries"); do
  if cargo run --release -p gc_bench -- "$@"; then
    if [ "$try" -gt 1 ]; then
      echo "::warning title=gc_bench::passed on run $try of $tries, gc_bench $* (an earlier run was over a budget; see the log above)"
    fi
    exit 0
  fi
  echo "gc_bench failed on run $try of $tries" >&2
done
echo "gc_bench failed all $tries runs" >&2
exit 1
