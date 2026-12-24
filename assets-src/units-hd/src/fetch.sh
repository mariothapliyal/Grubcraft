#!/bin/bash
# Puts the CC0 sources the unit scripts read into /tmp. MakeHuman base mesh: /tmp/mh (fetched by assets-src/demo-hd/samurai's
# fetch_makehuman.py on branch claude/project-thread-fpssd3). Skins and eyes: /tmp/mhp. ambientCG scans: /tmp/scan.
S=/mnt/project-files/assets-src/revamp/_shared
if [ -d $S/mhp ]; then mkdir -p /tmp/mhp /tmp/scan; cp -rn $S/mhp/. /tmp/mhp/; cp -rn $S/scan/. /tmp/scan/; [ -d $S/mh ] && mkdir -p /tmp/mh && cp -rn $S/mh/. /tmp/mh/; exit; fi
mkdir -p /tmp/mhp /tmp/scan
curl -sSL -A Mozilla/5.0 -o /tmp/mhp.zip http://files.makehumancommunity.org/asset_packs/makehuman_system_assets/makehuman_system_assets_cc0.zip && unzip -qo /tmp/mhp.zip -d /tmp/mhp
for a in Fabric045 Fabric062 Leather011 Metal032; do curl -sSL -A Mozilla/5.0 -o /tmp/$a.zip "https://ambientcg.com/get?file=${a}_1K-JPG.zip" && unzip -qo /tmp/$a.zip -d /tmp/scan/$a; done
