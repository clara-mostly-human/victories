#!/bin/sh
# spy-master to v18: r87 (8aba84ab9 plus the mixed final move), playbook isolation-mix.json. Way back: spy-master.v18.json (plain isolation.json) on r87, or spy-master.v17.json with r85-7b186c0
set -e
cd /Volumes/Projects/victris; P=fleet/playbooks
grep -q 48068d8 data/releases/r87-48068d8/release.json
[ "$(grep -c 'tree_pv_mix": 0.07' $P/spy-master.v18-mix.json)" = 3 ]; cmp $P/spy-master.json $P/spy-master.v17.json
cp $P/spy-master.v18-mix.json $P/spy-master.json.tmp && mv $P/spy-master.json.tmp $P/spy-master.json
data/bin/fleet deploy spy-master r87-48068d8 --version v18 --force "the final move drawn as a small game (7 hundredths of a move, all three maps), pillars 200, the searched dodge"
date -u +%T
