#!/bin/sh
# shock-trooper to v21: spy-master v16's program and settings with pillars generation 200. Way back: shock-trooper.v20.json, same release
set -e
cd /Volumes/Projects/victris
grep -q 00434b5f7 data/releases/r83-00434b5/release.json; [ "$(grep -c isolation-c220-p200 fleet/playbooks/shock-trooper.v21.json)" = 3 ]
echo "27161cf34a77d3378170eec8bcaded2a1eb17bc776fec7b0a395e4a83bc0a0f7  data/scout-nets/isolation-c220-p200/pillars-21.json" | shasum -a 256 -c
cp fleet/playbooks/shock-trooper.v21.json fleet/playbooks/shock-trooper.json.tmp && mv fleet/playbooks/shock-trooper.json.tmp fleet/playbooks/shock-trooper.json
data/bin/fleet deploy shock-trooper r83-00434b5 --version v21 --force "spy-master v16's program and settings with the newest pillars network (generation 200), as the owner asked; the ladder is the test"
