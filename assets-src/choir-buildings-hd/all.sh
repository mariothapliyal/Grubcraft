#!/bin/bash
# all.sh [--look]: build every model, check each, copy nothing. Logs in /tmp/log_<model>; results in /tmp/check.txt
cd "$(dirname "$0")"; export OMP_NUM_THREADS=1; T=/tmp/choir-lists; mkdir -p $T
ALL=${MODELS:-"resonator siphon spire cathedral grand-organ forge-of-facets harmonics-lab sanctum-of-echoes skyglass-loom bell-tower great-bell-tower prism-lance prism-spire chord-obelisk choral-obelisk light-curtain glass-wall singing-wall glass-span glass-sluice glass-stair shard-stakes glass-barricade shard-mine crystal-levee mirror-channel"}
echo $ALL | tr ' ' '\n' | xargs -P4 -I{} sh -c '/tmp/venv/bin/python build.py {} > /tmp/log_{} 2>&1'
: > /tmp/check.txt; for m in $ALL; do ./check.sh $m /tmp/out >> /tmp/check.txt; done; echo built >> /tmp/check.txt
