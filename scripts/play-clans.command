#!/bin/bash
# The Ember Clans in the new look: you against General-level computer players,
# all Ember Clans. Saves and replays go to .play/, apart from the real game's.
cd "$(dirname "$0")/.." || exit 1
mkdir -p .play
export GRUBCRAFT_SETTINGS="$PWD/.play/settings.ron"
export GC_REAL=1 GC_FOES=same GC_LEVEL=2
exec ./target/release/grubcraft --conquest land-mixed --seed "${1:-7}" --quality ultra
