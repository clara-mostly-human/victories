#!/bin/bash
# first.sh N..: the jobs of files m1max-queue-N.q go before all others. The others that nobody has yet are held (their claim is mine, names in `held`) until every job of
# those files is taken, then given back. Run it in the background; it needs no change to the workers.
cd /Users/me/Projects/victris/scratch/seven/queue
for i in "$@"; do grep '^# ' list/m1max-queue-$i.q; done | sed 's/^# //' | sort > want.$$
for f in in/*.q; do m=$(basename $f .q); grep -qx -- "$m" want.$$ && continue; [ -s out/$m.jsonl ] && continue; mkdir claims/$m 2>/dev/null && echo $m >> held; done
echo "$(date +%T) held $(wc -l < held) jobs, first: $(wc -l < want.$$) of files $*" >> first.log
while :; do n=0; while read m; do [ -d claims/$m ] || n=$((n+1)); done < want.$$; [ $n = 0 ] && break; sleep 5; done
mv held held.$$; while read m; do rmdir claims/$m; done < held.$$
echo "$(date +%T) all of files $* taken, $(wc -l < held.$$) jobs given back" >> first.log
