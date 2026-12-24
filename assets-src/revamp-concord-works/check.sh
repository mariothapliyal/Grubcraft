#!/bin/bash
# check.sh MODELS_DIR: the delivery checks on every set
P=${PY:-python}; $P "$(dirname "$0")/check_clear.py" "$1"
c(){ bash /mnt/project-files/tools/check-model "$1/$2" --kind wall --triangles "$3" 2>&1 | grep -E "^(PASS|FAIL)|WRONG|note" | cut -c1-240; }
c "$1" bridge 4200,1600,450,170; c "$1" weir 6700,2400,1400,200; c "$1" earth-ramp 9500,3700,700,290; c "$1" stakes 1200,800,100,70; c "$1" barricade 1600,820,270,112
