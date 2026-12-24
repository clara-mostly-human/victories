#!/bin/sh
# arena-tb stops after gen 10 (plan GENS 10). The scorer needs d10/, which only gen 11 would make, so
# make it from n10; after both n10 scoring sets are pushed, stop the scorer and the every-net pusher.
AT=/Volumes/Projects/victris/data/az/scratch-atb; D=$AT/arena-tb
while pgrep -f "scratch-atb/fogloop.sh" >/dev/null; do sleep 60; done
[ -s $D/n10.json ] && [ ! -s $D/d10/arena-21.json ] && { mkdir -p $D/d10; cp $D/n10.json $D/d10/arena-21.json; }
echo "$(date -u +%H:%M:%SZ) loop ended; d10 made" >> $AT/start.log
until grep -q "arena-tb10-vtaker" $AT/pushc.log 2>/dev/null; do sleep 60; done
touch $AT/STOPVK $AT/STOPEACH; echo "$(date -u +%H:%M:%SZ) n10 scored and pushed; arena-tb done" >> $AT/start.log
