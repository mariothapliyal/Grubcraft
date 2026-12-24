#!/bin/bash
# queue.sh UNIT... : build units one after another, each followed by the model check
cd "$(dirname "$0")"; for u in "$@"; do ./run.sh $u >/dev/null 2>&1; s=${u//_/-}; bash /mnt/project-files/tools/check-model /tmp/cc/out/$s > /tmp/cc/out/$s.check 2>&1; echo "$(date +%T) $u $(grep -a 'levels\|Error' /tmp/cc/out/$u.raw | tail -1) $(head -1 /tmp/cc/out/$s.check)" >> /tmp/cc/queue.log; done
