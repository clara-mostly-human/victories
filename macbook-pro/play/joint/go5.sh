#!/bin/bash
# 12 games of the joint search (folder in `src`) without the Neural Engine against today's. The solving goes on on the two slow cores.
S=/Users/me/Projects/victris/scratch; R=/Users/me/Projects/victris/repo; N=$S/netmatch; J=$S/play/joint; cd $J
. $S/env.sh; export NETS=$S/live/nets JOINT_MODELS=$S/live/ane-air MODELS=$S/live/ane-air
say() { echo "$(date +%T) $*" >> $J/go.log; }
all() { for c in $(pgrep -P $1); do all $c; done; kill $1 2>/dev/null; }   # a program of ours with what it started
run() { # SECONDS OUT CMD...: ended after so long, under 20% free memory, or by the file `stop`
    local t=$(( $(date +%s) + $1 )) o=$2; shift 2; "$@" > $o 2>&1 & local p=$! f
    while kill -0 $p 2>/dev/null; do
        f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
        if [ "${f:-100}" -lt 20 ] || [ -e $J/stop ] || [ $(date +%s) -gt $t ]; then say "ended $1 with $f% free"; all $p; fi
        sleep 2
    done
}
for m in columns-21 pillars-21; do
    run 3000 $m.out sh joint-games-2.sh $S/$(cat src) $m 700 3 j16384t8; say "$(cat src) $m: $(grep -c 'GAME' $m.out) games"
done
say "12 games done"
