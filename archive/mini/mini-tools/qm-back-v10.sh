#!/bin/sh
# way back for quarter-master: r60-560bb83 with the playbook it had as v10, under a label the caller picks
set -e
cd /Volumes/Projects/victris
cp fleet/playbooks/quarter-master.v10.json fleet/playbooks/quarter-master.json.tmp && mv fleet/playbooks/quarter-master.json.tmp fleet/playbooks/quarter-master.json
data/bin/fleet deploy quarter-master r60-560bb83 --version "${1:-v10}" --force "back to v10's build"
