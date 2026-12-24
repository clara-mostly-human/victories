#!/bin/bash
# the columns bot with a price on moves that leave safety against today's bot, then today's against itself (run.sh of movement-map/match);
# ended when less than 18% of the memory is free, or by a file `stop` (`next`: only the run under way)
S=/Users/me/Projects/victris/scratch; K=$S/price; cd $K; . $S/env.sh
say() { echo "$(date +%T) $*" >> $K/go.log; }
all() { for c in $(pgrep -P $1); do all $c; done; kill $1 2>/dev/null; }
run() { bash run.sh $K "$@" > run-$1.out 2>&1 & local p=$! f
  while kill -0 $p 2>/dev/null; do
    f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
    if [ "${f:-100}" -lt 18 ] || [ -e stop ] || [ -e next ]; then say "ended $1 with $f% free"; all $p; rm -f next; fi
    sleep 2
  done; }
say begin; run price 100 20000 5000 5; say "price ended"; [ -e stop ] || { run same 50 20000 7000 5; say "same ended"; }; say done
