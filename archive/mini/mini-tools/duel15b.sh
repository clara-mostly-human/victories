#!/bin/sh
# quarter-master off the ladder, then main's speed test and play test, v15 (r90-3b25137) against v13 (r86-9a7ccb5), each with its own bot file. The bot stays off until I decide
S=/private/tmp/claude-501/s/780094771699/scratchpad; V=/Volumes/Projects/victris; P=$V/fleet/playbooks; D=$S/duel15; cd $V
rm -rf $D; mkdir -p $D/v15/playbooks $D/v13/playbooks
ln -s $V/data/releases/r90-3b25137/marshal $D/v15/marshal; ln -s $V/data/releases/r86-9a7ccb5/marshal $D/v13/marshal
cp $P/quarter-master.v15.json $D/v15/playbooks/default.json; cp $P/quarter-master.v13.json $D/v13/playbooks/default.json
data/bin/fleet stop quarter-master --reason "speed and play test of v15 against v13 on the same Neural Engine"
n=0; while [ $n -lt 60 ]; do pgrep -f "releases/r86-9a7ccb5/marshal" >/dev/null || break; n=$((n+1)); sleep 10; done
date -u +"%T quarter-master is off (waited $((n*10)) s, still running: $(pgrep -f 'releases/r86-9a7ccb5/marshal' | wc -l | tr -d ' '))"
cd /Volumes/Projects/victris-link/field-marshal && git log -1 --format=%h && cargo build --release --locked -p victris-fleet > $S/mend/fleet-build.log 2>&1 || { echo "fleet not built"; tail -3 $S/mend/fleet-build.log; exit 1; }
cp target/release/fleet $S/fleet-main; F=$S/fleet-main; cd $V; $F speed 2>&1 | head -2; python3 -I $S/quiet2.py
date -u +"%T speed"; $F speed $D/v13 $D/v15 $D/v15 $D/v13 2>&1 | cut -c1-400
date -u +"%T duel"; $F duel $D/v15 $D/v13 --games 24 --at-once 1 --seed 1 > $S/mend/duel15.log 2>&1; echo "duel exit $?"
grep -v '^{' $S/mend/duel15.log | cut -c1-300; date -u +"%T done"
