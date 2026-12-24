#!/bin/bash
# check.sh MODELS_DIR: joints and heights, then the delivery check
P=${PY:-python}; $P "$(dirname "$0")/check_joints.py" "$1"
c(){ bash /mnt/project-files/tools/check-model "$1/$2" --kind wall --triangles "$3" 2>&1 | grep -E "^(PASS|FAIL)|WRONG" | cut -c1-240; }
c "$1" earth-bank 2000,1100,400,140; c "$1" moat 2050,650,170,90
