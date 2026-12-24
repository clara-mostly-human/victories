#!/bin/sh
# quarter-master to v11: 560bb83 plus track_unseen (da53bdfc0). the owner 2026-12-22 19:00Z: scouts are free to swap
set -e
cd /Volumes/Projects/victris
R=$1; [ -x data/releases/$R/marshal ]; grep -q da53bdfc035d data/releases/$R/release.json; grep -q '"track_unseen": true' fleet/playbooks/quarter-master.v11.json
cp fleet/playbooks/quarter-master.v11.json fleet/playbooks/quarter-master.json.tmp && mv fleet/playbooks/quarter-master.json.tmp fleet/playbooks/quarter-master.json
data/bin/fleet deploy quarter-master $R --version v11 --force "560bb83 plus track_unseen (what a hidden opponent did), to measure that one switch against foot-soldier"
