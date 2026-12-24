#!/bin/bash
# stages2.sh: as stages.sh, for file 47 after them, each in the order it has (workers go by name): the next group comes into in/ when all of the last are taken
cd /Users/me/Projects/victris/scratch/seven/queue
until grep -q "all are taken" stages.log; do sleep 5; done
for f in 47; do for g in $(grep '^# ' list/m1max-queue-$f.q | cut -c3- | sed 's/-[0-9]*$//' | uniq); do
  mv later/$f/$g-*.q in/; echo "$(date +%T) $g of file $f is in the queue" >> stages.log
  while :; do n=0; for q in in/$g-*.q; do m=$(basename $q .q); [ -d claims/$m ] || [ -s out/$m.jsonl ] || n=1; done; [ $n = 0 ] && break; sleep 5; done
done; done; echo "$(date +%T) file 47 is all taken" >> stages.log
