#!/bin/sh
# quarter-master to v12 (cad296c2e). Only on the coordinator's word. Way back: qm-back-v11.sh
set -e
cd /Volumes/Projects/victris
R=$(ls data/releases | grep cad296c); grep -q cad296c2e445 data/releases/$R/release.json; grep -q tree_pv_fog_timers fleet/playbooks/quarter-master.v12.json
cp fleet/playbooks/quarter-master.v12.json fleet/playbooks/quarter-master.json.tmp && mv fleet/playbooks/quarter-master.json.tmp fleet/playbooks/quarter-master.json
data/bin/fleet deploy quarter-master $R --version v12 --force "v11 plus better reload times and shot origins for a hidden opponent"
