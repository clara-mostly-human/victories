#!/bin/sh
# shock-trooper to v23 once its release has passed and v22 has 50 games: a13776345 (8aba84ab9 plus the hidden-step rule, columns and pillars) with open map network 70. Way back: shock-trooper.v23.json (isolation-open.json) on the same release, or shock-trooper.v22.json with r85-7b186c0
S=/private/tmp/claude-501/s/780094771699/scratchpad; L=$S/release-a13776345.log
while ! grep -q "^release r\|^fleet: " $L 2>/dev/null; do sleep 10; done
grep "^release r" $L || { echo "the release failed"; grep "^fleet: \|panicked\|test failed" $L; exit 1; }
R=$(grep "^release r" $L | awk '{print $2}'); python3 -I $S/at50.py shock-trooper v22 50
set -e
cd /Volumes/Projects/victris; P=fleet/playbooks; grep -q a13776345 data/releases/$R/release.json
[ "$(grep -c 'setups@dec23b' $P/shock-trooper.v23-steps-pillars.json)" = 2 ]; [ "$(ls data/scout-nets/setups/*.pack | wc -l | tr -d ' ')" = 4 ]; cmp $P/shock-trooper.json $P/shock-trooper.v22.json
cp $P/shock-trooper.v23-steps-pillars.json $P/shock-trooper.json.tmp && mv $P/shock-trooper.json.tmp $P/shock-trooper.json
data/bin/fleet deploy shock-trooper $R --version v23 --force "hidden steps chosen by how open they are to a winning setup (columns and pillars), open map network 70, the searched dodge"
date -u +%T
