#!/bin/bash
# deliver.sh MODEL...: check the built model in /tmp/out and, if it passes, copy it to the project's shared folder
cd "$(dirname "$0")"; R=/mnt/project-files/assets-src/revamp/choir; mkdir -p $R/_previews
for m; do r=$(./check.sh $m /tmp/out); if [[ $r == PASS* ]]; then mkdir -p $R/$m; cp /tmp/out/$m/* $R/$m/; for i in $m ${m}_states; do [ -f /tmp/look/$i.jpg ] && cp /tmp/look/$i.jpg $R/_previews/; done; echo "delivered $m ($(ls $R/$m | wc -l) files)"; else echo "NOT delivered: $r"; fi; done
