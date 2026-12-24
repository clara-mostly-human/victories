#!/bin/sh
# shock-trooper to v13: spy-master v11's build, nets and settings (the owner 2026-12-22 19:00Z: scouts are free to swap)
set -e
cd /Volumes/Projects/victris/fleet/playbooks
grep -q big-gpu-v11d shock-trooper.v13.json; [ -f shock-trooper.v12.json ]
cp shock-trooper.v13.json shock-trooper.json.tmp && mv shock-trooper.json.tmp shock-trooper.json
cd /Volumes/Projects/victris
data/bin/fleet deploy shock-trooper r70-eb086eb --version v13 --force "same build, nets and settings as spy-master v11, to read v11 on twice the games; v12's batched search is already known to be weaker"
