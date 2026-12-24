#!/bin/sh
# spy-master to v12: v11 plus track_unseen (06de7b524). the owner 2026-12-22 19:00Z: scouts are free to swap
set -e
cd /Volumes/Projects/victris
grep -q '"track_unseen": true' fleet/playbooks/spy-master.v12.json; grep -q 06de7b5245fc data/releases/r73-06de7b5/release.json
cp fleet/playbooks/spy-master.v12.json fleet/playbooks/spy-master.json.tmp && mv fleet/playbooks/spy-master.json.tmp fleet/playbooks/spy-master.json
data/bin/fleet deploy spy-master r73-06de7b5 --version v12 --force "v11 with the better guess of a hidden opponent (track_unseen); shock-trooper has played plain v11 beside it"
data/bin/fleet resume spy-master
