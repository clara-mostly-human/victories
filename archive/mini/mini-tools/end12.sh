#!/bin/sh
# stops my duel (process $1) after $2 games, keeps the bots' logs, and sums up both sides
S=/private/tmp/claude-501/s/780094771699/scratchpad; G=$S/mend/duel15.log; T=$(python3 -I -c 'import tempfile;print(tempfile.gettempdir())')/fleet-test-$1
while [ "$(grep -c '^{' $G)" -lt $2 ] && kill -0 $1 2>/dev/null; do sleep 2; done
mkdir -p $S/duel15/logs; cp -R $T/. $S/duel15/logs/; kill $1 2>/dev/null; date -u +"%T stopped after $(grep -c '^{' $G) games"; sleep 3
python3 -I $S/duelsum.py $G $S/duel15/logs
