#!/bin/sh
# finishrun2.sh RUNDIR NAME LAST DONEPUSH: finishrun.sh, but it also stops the lesson arena that the loop
# has just started for generation LAST+1 (pkill of the loop alone left that arena running).
C=$1; R=$2; G=$3; K=$4
until [ -s $C/$R/n$G.json ] && [ -s $C/$R/d$G/arena-21.json ]; do sleep 30; done
LP=$(pgrep -f "$C/fogloop.sh"); kids=""; for p in $LP; do kids="$kids $(ps -axo pid,ppid | awk -v p=$p '$2==p {print $1}')"; done
kill $LP 2>/dev/null; kill $kids 2>/dev/null; kill -CONT $kids 2>/dev/null
echo "$(date -u +%H:%M:%SZ) n$G made; loop stopped with its next-generation arena (pids $LP /$kids)" >> $C/start.log
until grep -q "$K" $C/pushc.log 2>/dev/null; do sleep 60; done
touch $C/STOPVK $C/STOPEACH; echo "$(date -u +%H:%M:%SZ) last scores pushed; scorer and pusher stopped" >> $C/start.log
