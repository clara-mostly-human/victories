#!/bin/sh
# v16 with the mixed network folder: out, GPU test, on again (or back as it was if the test fails)
S=/private/tmp/claude-501/s/780094771699/scratchpad/spy16; D=/Volumes/Projects/victris; cd $D
data/bin/fleet stop spy-master --reason "GPU test of its next version's network, about a minute"
trap 'cd $D; data/bin/fleet resume spy-master; date -u +"%T spy-master resumed"' EXIT
n=0; while pgrep -f "releases/.*/marshal --bot spy-master" >/dev/null; do sleep 1; n=$((n+1)); [ $n -gt 500 ] && { echo "it did not stop"; exit 1; }; done
date -u +"%T spy-master out"
(cd /Volumes/Projects/victris-waves/field-marshal && GPUSEARCH_NETS=$D/data/scout-nets/isolation-c220-p140-mix nice -n 10 cargo test --release -p victris-gpusearch --test metal -- --nocapture) > $S/metal.log 2>&1; r=$?
date -u +"%T GPU test exit $r"; tail -3 $S/metal.log; [ $r = 0 ] || exit 1
date +%s000 > $S/v16-from.txt; cp fleet/playbooks/spy-master.v16.json fleet/playbooks/spy-master.json && data/bin/fleet deploy spy-master r83-00434b5 --version v16 --force "newer columns network, and the opponent moves out of sight read right on pillars only" 2>&1 | tail -3
