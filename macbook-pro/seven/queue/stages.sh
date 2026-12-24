#!/bin/bash
# stages.sh: files 45, 46, 44 one after the other, each in the order it has (workers go by name): the next group comes into in/ when all of the last are taken
cd /Users/me/Projects/victris/scratch/seven/queue
for f in 45 46 44; do for g in $(grep '^# ' list/m1max-queue-$f.q | cut -c3- | sed 's/-[0-9]*$//' | uniq); do
  mv later/$f/$g-*.q in/; echo "$(date +%T) $g of file $f is in the queue" >> stages.log
  while :; do n=0; for q in in/$g-*.q; do m=$(basename $q .q); [ -d claims/$m ] || [ -s out/$m.jsonl ] || n=1; done; [ $n = 0 ] && break; sleep 5; done
done; done; echo "$(date +%T) all are taken" >> stages.log
