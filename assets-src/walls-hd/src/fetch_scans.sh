#!/bin/sh
# CC0 surface scans from ambientCG, into $1 (default /tmp/scan). Not committed: the baked maps are.
D=${1:-/tmp/scan}; mkdir -p "$D"
for a in Rock030 Concrete034 Plaster007 Wood060 Wood051 Metal046B Metal038 Rope001 Fabric030 Ground048 Moss002; do
  [ -d "$D/$a" ] || { curl -sfL "https://ambientcg.com/get?file=${a}_1K-JPG.zip" -o "$D/$a.zip" && mkdir "$D/$a" && unzip -qo "$D/$a.zip" -d "$D/$a"; } &
done; wait
