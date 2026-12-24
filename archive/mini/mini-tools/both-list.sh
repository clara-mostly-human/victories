#!/bin/sh
# spy-master to v17 and shock-trooper to v22: r85 (rounding mend, turns missing from the list on columns and pillars). Way back: spy-master.v16.json, shock-trooper.v21.json with r83-00434b5
set -e
cd /Volumes/Projects/victris
grep -q 7b186c03a data/releases/r85-7b186c0/release.json
P=fleet/playbooks
[ "$(grep -c isolation-c220-p200 $P/shock-trooper.v22.json)" = "$(grep -c isolation-c220-p200 $P/shock-trooper.v21.json)" ]; [ "$(grep -c isolation-c220-p200 $P/spy-master.v17.json)" = 0 ]
for f in shock-trooper.v22 spy-master.v17; do [ "$(grep -c 'tree_pv_frost_reach": true' $P/$f.json)" = 2 ] && [ "$(grep -c 'tree_pv_whole_list": true' $P/$f.json)" = 2 ]; done
cmp $P/shock-trooper.json $P/shock-trooper.v21.json; cmp $P/spy-master.json $P/spy-master.v16.json
W="sums of results on the GPU rounded by chance (fault 31), and the turns the search never had, on columns and pillars"
for x in "spy-master v17" "shock-trooper v22"; do set -- $x; cp $P/$1.$2.json $P/$1.json.tmp && mv $P/$1.json.tmp $P/$1.json; data/bin/fleet deploy $1 r85-7b186c0 --version $2 --force "$W"; done
date -u +%T
