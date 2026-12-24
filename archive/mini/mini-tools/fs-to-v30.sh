#!/bin/sh
# foot-soldier to v30 (09d62aa83, small blind-trained columns network). the owner's yes 2026-12-23 00:46:04Z. Way back: fs-back-v29.sh
set -e
cd /Volumes/Projects/victris
R=$(ls data/releases | grep 09d62aa); grep -q 09d62aa83 data/releases/$R/release.json; grep -q scout-nets/blind-small-a fleet/playbooks/foot-soldier.v30.json
cp fleet/playbooks/foot-soldier.v30.json fleet/playbooks/foot-soldier.json.tmp && mv fleet/playbooks/foot-soldier.json.tmp fleet/playbooks/foot-soldier.json
data/bin/fleet deploy foot-soldier $R --version v30 --force "small columns network taught from the blind self-play (the owner's yes 00:46Z)"
