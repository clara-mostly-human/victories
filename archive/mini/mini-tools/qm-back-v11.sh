#!/bin/sh
set -e
cd /Volumes/Projects/victris
cp fleet/playbooks/quarter-master.v11.json fleet/playbooks/quarter-master.json.tmp && mv fleet/playbooks/quarter-master.json.tmp fleet/playbooks/quarter-master.json
data/bin/fleet deploy quarter-master r72-da53bdf --version v11 --force "back to v11"
