#!/bin/sh
# Switch spy-master to v11 (r70-eb086eb, nets big-gpu-v11d). Only on the owner's own yes in the thread.
set -e
cd /Volumes/Projects/victris
grep -q big-gpu-v11d fleet/playbooks/spy-master.v11.json
! grep -q tree_pv_flow_armed fleet/playbooks/spy-master.v11.json
cp fleet/playbooks/spy-master.v11.json fleet/playbooks/spy-master.json.tmp && mv fleet/playbooks/spy-master.json.tmp fleet/playbooks/spy-master.json
data/bin/fleet deploy spy-master r70-eb086eb --version v11 --force "v11: GPU search 86bffad8d plus the slow-clearing fix (34d191800), tests eb086ebae; nets big-gpu-v11d (columns-small3-plain, pillars-small3-plain); 1,200,000 nodes, 2w2048n512: $1"
