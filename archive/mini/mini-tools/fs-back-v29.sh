#!/bin/sh
set -e
cd /Volumes/Projects/victris
cp fleet/playbooks/foot-soldier.v29.json fleet/playbooks/foot-soldier.json.tmp && mv fleet/playbooks/foot-soldier.json.tmp fleet/playbooks/foot-soldier.json
data/bin/fleet deploy foot-soldier r60-560bb83 --version v29 --force "back to the playbook and release before v30"
