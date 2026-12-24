#!/bin/bash
# stages3.sh: as stages.sh, after file 47, for the files whose numbers are in stages.next, one after the other; waits for more. Ends by a file stop-stages
cd /Users/me/Projects/victris/scratch/seven/queue; i=1
until grep -q "file 47 is all taken" stages.log; do sleep 5; done
while [ ! -e stop-stages ]; do f=$(sed -n ${i}p stages.next 2>/dev/null); [ -z "$f" ] && { sleep 10; continue; }; i=$((i+1))
  for g in $(grep '^# ' list/m1max-queue-$f.q | cut -c3- | sed 's/-[0-9]*$//' | uniq); do
    mv later/$f/$g-*.q in/ || continue; echo "$(date +%T) $g of file $f is in the queue" >> stages.log
    while :; do n=0; for q in in/$g-*.q; do m=$(basename $q .q); [ -d claims/$m ] || [ -s out/$m.jsonl ] || n=1; done; [ $n = 0 ] && break; sleep 5; done
  done; echo "$(date +%T) file $f is all taken" >> stages.log
done
