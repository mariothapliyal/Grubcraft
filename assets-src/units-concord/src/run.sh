#!/bin/bash
# run.sh UNIT_SCRIPT : build one unit into /tmp/cc/out, log beside it
cd "$(dirname "$0")"; n=$(basename $1 .py); mkdir -p /tmp/cc/out; /tmp/venv/bin/python units/$n.py > /tmp/cc/out/$n.raw 2>&1; grep -aE '^\[|Error|error|File "/home' /tmp/cc/out/$n.raw | tail -${2:-25}
