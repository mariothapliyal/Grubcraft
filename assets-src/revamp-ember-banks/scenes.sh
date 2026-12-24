#!/bin/bash
# scenes.sh MODELS_DIR OUT_DIR: preview pictures (Blender, not the game's lighting)
P=${PY:-python}; R=$(dirname "$0")/render.py; O=$2; T=.42,.03,.02
b=$1/earth-bank/earth-bank; m=$1/moat/moat
r(){ GZ=${G:-0} $P "$R" "$O/$1" ${W:-1300} ${H:-850} ${N:-40} "$2" "$3" $T >/dev/null 2>&1 || echo "render $1 failed"; }
L=_lod0.glb
want(){ [ -z "$ONLY" ] || [[ " $ONLY " == *" $1 "* ]]; }
# a run that bends the way the game bends it: each straight piece turned a little
want bank && r bank.png "$b$L@0,-2,0;${b}_b$L@0,-1,0;$b$L@0,0,0;${b}_damaged$L@0,1,0;$b$L@.09,2,-10;$b$L@.35,2.95,-20;${b}_end$L@.75,3.85,154" "4.6,-4.6,3.1>.1,.3,.1@42"
want bankset && r bankset.png "${b}_corner$L@-3,0,0;${b}_tee$L@-1,0,0;${b}_cross$L@1,0,0;${b}_lone$L@3,0,0;${b}_stage1$L@-3,2.4,0;${b}_stage2$L@-1,2.4,0;${b}_damaged$L@1,2.4,0;${b}_b$L@3,2.4,0" "0,-6.5,6.2>0,.9,0@48"
export HOLES='-.55,-2.5,.55,3.1;-.4,3.1,.4,3.4;2.05,-2.5,3.15,3.1;2.2,3.1,3,3.4'
want moat && r moat.png "$m$L@0,-2,0;$m$L@0,-1,0;${m}_causeway$L@0,0,0;$m$L@0,1,0;${m}_damaged$L@0,2,0;${m}_end$L@0,3,180;${m}_full$L@2.6,-2,0;${m}_full$L@2.6,-1,0;${m}_causeway$L@2.6,0,0;${m}_full$L@2.6,1,0;${m}_damaged-full$L@2.6,2,0;${m}_end-full$L@2.6,3,180" "4.6,-5.2,4.6>1.2,.1,-.2@42"
export HOLES='-.55,-3.5,1.55,3.1;-.4,3.1,1.4,3.4;2.45,-3.5,4.55,3.1;2.6,3.1,4.4,3.4'; z="${m}_side"
want wide && r moat-wide.png "$z$L@0,-3,0;$z$L@1,-3,180;$z$L@0,-2,0;$z$L@1,-2,180;$z$L@0,-1,0;$z$L@1,-1,180;$z$L@0,1,0;$z$L@1,1,180;$z$L@0,2,0;$z$L@1,2,180;${m}_causeway-side$L@0,0,0;${m}_causeway-side$L@1,0,180;${z}-end-b$L@0,3,180;${z}-end$L@1,3,180;$z-full$L@3,-3,0;$z-full$L@4,-3,180;$z-full$L@3,-2,0;$z-full$L@4,-2,180;$z-full$L@3,-1,0;$z-full$L@4,-1,180;$z-full$L@3,1,0;$z-full$L@4,1,180;$z-full$L@3,2,0;$z-full$L@4,2,180;${m}_causeway-side$L@3,0,0;${m}_causeway-side$L@4,0,180;${z}-end-b-full$L@3,3,180;${z}-end-full$L@4,3,180" "6.6,-6.4,5.6>2.1,.2,-.2@42"
export HOLES='-3.5,-.5,-2.5,.5;-1.55,-.5,-.5,.5;.5,-.5,1.5,.5;2.6,-.4,3.4,.4;-3.55,1.9,-2.45,2.9;-1.55,1.9,-.45,2.9;.05,1.9,3.15,2.9'
want moatset && r moatset.png "${m}_corner$L@-3,0,0;${m}_tee$L@-1,0,0;${m}_cross-full$L@1,0,0;${m}_lone$L@3,0,0;${m}_stage1$L@-3,2.4,0;${m}_stage2$L@-1,2.4,0;${m}_side$L@.6,2.4,0;${m}_middle$L@1.6,2.4,0;${m}_side$L@2.6,2.4,180" "0,-6.5,6.6>0,.9,-.2@48"
true
