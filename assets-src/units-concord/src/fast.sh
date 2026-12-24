#!/bin/bash
# fast.sh UNIT... : re-export and deliver units from their last bake
cd "$(dirname "$0")"; for u in "$@"; do (QUICK=1 ./run.sh $u | tail -1; ./deliver.sh ${u//_/-} | grep -a "WRONG\|delivered") & done; wait
