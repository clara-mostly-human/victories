#!/bin/sh
# Back to what runs now: r67-e6e927a with the v10 playbook.
set -e
cd /Volumes/Projects/victris
cp fleet/playbooks/spy-master.v10.json fleet/playbooks/spy-master.json.tmp && mv fleet/playbooks/spy-master.json.tmp fleet/playbooks/spy-master.json
data/bin/fleet deploy spy-master r67-e6e927a --version v10 --force "back from v11 to v10 as it ran before: $1"
