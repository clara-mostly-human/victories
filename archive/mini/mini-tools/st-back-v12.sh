#!/bin/sh
# way back for shock-trooper: the build and playbook it had as v12, under a new label chosen by the caller
set -e
cd /Volumes/Projects/victris
cp fleet/playbooks/shock-trooper.v12.json fleet/playbooks/shock-trooper.json.tmp && mv fleet/playbooks/shock-trooper.json.tmp fleet/playbooks/shock-trooper.json
data/bin/fleet deploy shock-trooper r63-89a0f94 --version "${1:-v12}" --force "back to v12's build"
