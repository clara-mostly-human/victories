#!/bin/sh
# waits for 50 clean games of spy-master v18, then puts v19 live (started by hand only once the offline games were fine)
S=/private/tmp/claude-501/s/780094771699/scratchpad; python3 -I $S/at50.py spy-master v18 50; set -e
cd /Volumes/Projects/victris; P=fleet/playbooks; grep -q 48068d8 data/releases/r87-48068d8/release.json; cmp $P/spy-master.json $P/spy-master.v18-mix.json
cp $P/spy-master.v19.json $P/spy-master.json.tmp && mv $P/spy-master.json.tmp $P/spy-master.json
data/bin/fleet deploy spy-master r87-48068d8 --version v19 --force "open map network 80 with the settings of its lessons there; columns and pillars unchanged"
date -u +%T
