#!/bin/sh
# foot-soldier to v33 once the link's release has passed: its brain on the Air (257864970, air-bot-playbook.json), the local one is v31's playbook. Way back: foot-soldier.v31.json with r76-09d62aa
S=/private/tmp/claude-501/s/780094771699/scratchpad; L=$S/release-link.log
while ! grep -q "^release r\|^fleet: " $L 2>/dev/null; do sleep 5; done
grep "^release r" $L || { echo "the release failed"; grep "^fleet: \|panicked\|test failed" $L; exit 1; }
R=$(grep "^release r" $L | awk '{print $2}'); set -e
cd /Volumes/Projects/victris; P=fleet/playbooks; cmp $P/foot-soldier.json $P/foot-soldier.v31.json
cp $P/foot-soldier.v33.json $P/foot-soldier.json.tmp && mv $P/foot-soldier.json.tmp $P/foot-soldier.json
data/bin/fleet deploy foot-soldier $R --version v33 --force "one bot with a whole Mac to itself: its brain runs on the Air, the local one stands in when a turn is late (the owner, 2026-12-23)"
date -u +%T
