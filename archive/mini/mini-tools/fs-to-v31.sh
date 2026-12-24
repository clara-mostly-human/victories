#!/bin/sh
# foot-soldier to v31: v30's program with v29's networks and settings on every map. RUN ONLY ON MIKE'S OWN YES. Way back: foot-soldier.v30.json, same release
set -e
cd /Volumes/Projects/victris
grep -q 09d62aa83 data/releases/r76-09d62aa/release.json; ! grep -q blind-small-a fleet/playbooks/foot-soldier.v31.json
cp fleet/playbooks/foot-soldier.v31.json fleet/playbooks/foot-soldier.json.tmp && mv fleet/playbooks/foot-soldier.json.tmp fleet/playbooks/foot-soldier.json
data/bin/fleet deploy foot-soldier r76-09d62aa --version v31 --force "columns back to v29's network; v30's stood still and lost hp to the closing zone (the owner's yes)"
data/bin/fleet resume foot-soldier
