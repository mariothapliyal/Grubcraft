#!/bin/bash
# Double-click to fly around the new battlefield. Loading takes about ten seconds.
cd "$(dirname "$0")" || exit 1
echo "W A S D move, Q and E down and up, drag to look, scroll changes speed, Shift goes faster, Esc closes."
[ -x target/release/battlefield ] || cargo build --release || exit 1
exec ./target/release/battlefield --window --cam 72,14,101,-36,-11,42
