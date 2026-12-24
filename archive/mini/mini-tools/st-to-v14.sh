#!/bin/sh
# shock-trooper to v14: v11 with the columns network that trained blind from scratch, and track_unseen (74027c25b). Way back: shock-trooper.v13.json on r70-eb086eb
set -e
cd /Volumes/Projects/victris
grep -q 'isolation-c60' fleet/playbooks/shock-trooper.v14.json; grep -q 74027c25b006 data/releases/r74-74027c2/release.json
cp fleet/playbooks/shock-trooper.v14.json fleet/playbooks/shock-trooper.json.tmp && mv fleet/playbooks/shock-trooper.json.tmp fleet/playbooks/shock-trooper.json
data/bin/fleet deploy shock-trooper r74-74027c2 --version v14 --force "v11 with the columns network that trained blind from scratch, and the better guess of a hidden opponent"
data/bin/fleet resume shock-trooper
