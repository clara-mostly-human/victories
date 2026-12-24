#!/bin/sh
# when spy-master v15 has 3 games: off the ladder between two games, the whole-chip check in its place, and back
S=/private/tmp/claude-501/s/780094771699/scratchpad/waves-kit15; D=/Volumes/Projects/victris; cd $D
q() { python3 -I -c "import sqlite3;print(sqlite3.connect('file:$D/data/fleet.db?mode=ro',uri=True).execute(\"select count(*) from matches where bot='spy-master' and version='v15' and result is not null\").fetchone()[0])"; }
while [ "$(q)" -lt 3 ]; do sleep 20; done
data/bin/fleet stop spy-master --reason "a 3-minute check of the whole-chip search in its place"
trap 'cd $D; data/bin/fleet resume spy-master; date -u +"%T spy-master resumed"' EXIT
n=0; while pgrep -f "releases/.*/marshal --bot spy-master" >/dev/null; do sleep 1; n=$((n+1)); [ $n -gt 500 ] && { echo "it did not stop"; exit 1; }; done
date -u +"%T spy-master out"; date +"%s start" >> $S/times.log
export NETS=$D/data/scout-nets/isolation-c160-p140 MODELS=$1
cd $S; sh mini-check-14.sh /Volumes/Projects/victris-waves check; date -u +"%T check done"; sh mini-check-14.sh /Volumes/Projects/victris-waves lines; date +"%s end" >> $S/times.log; date -u +"%T lines done"
