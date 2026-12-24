#!/bin/sh
# after the speed tests: shock-trooper stays out, one offline columns game of v15 beside spy-master; it stays out until I switch it
S=/private/tmp/claude-501/s/780094771699/scratchpad; D=/Volumes/Projects/victris
O=/private/tmp/claude-501/-Volumes-Projects-infra-ha/d709f834-ce23-484e-912a-69534535f8e0/tasks/b37im1u9q.output
until grep -q "both set back" $O || ! pgrep -f waves-kit4/run45.sh >/dev/null; do sleep 0.5; done
cd $D && data/bin/fleet stop shock-trooper --reason "one short offline columns game with its next version (v15), then the switch"
n=0; while pgrep -f "releases/.*/marshal --bot shock-trooper" >/dev/null; do sleep 1; n=$((n+1)); [ $n -gt 420 ] && { echo "it did not stop"; exit 1; }; done
date -u +"%T shock-trooper out"; rm -f $S/short12/logs/*; cd $S/short12
node duel-col.mjs --a $D/data/releases/r74-74027c2/marshal --a-playbooks $D/fleet/playbooks/shock-trooper.v15.json --b $D/data/releases/r60-560bb83/marshal --b-playbooks $S/short12/b.json --games 1 --seed 23 --max-load 100 --pause-file $S/short12/none
date -u +"%T game done"
