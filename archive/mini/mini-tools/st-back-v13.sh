#!/bin/sh
set -e
cd /Volumes/Projects/victris
cp fleet/playbooks/shock-trooper.v13.json fleet/playbooks/shock-trooper.json.tmp && mv fleet/playbooks/shock-trooper.json.tmp fleet/playbooks/shock-trooper.json
data/bin/fleet deploy shock-trooper r70-eb086eb --version v13 --force "back to v11's build"
data/bin/fleet resume shock-trooper
