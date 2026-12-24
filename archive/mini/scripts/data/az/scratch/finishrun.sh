#!/bin/sh
# finishrun.sh RUNDIR NAME LAST DONEPUSH: when RUNDIR/NAME/nLAST.json exists and dLAST/ has been made (the
# loop idles once its plan is done, after making dLAST for scoring), stop the run's loop; once DONEPUSH
# appears in RUNDIR/pushc.log (the last scoring push), stop its scorer and every-net pusher.
C=$1; R=$2; G=$3; K=$4
until [ -s $C/$R/n$G.json ] && [ -s $C/$R/d$G/arena-21.json ]; do sleep 60; done
sleep 120; pkill -f "$C/fogloop.sh"; echo "$(date -u +%H:%M:%SZ) n$G made; idle loop stopped" >> $C/start.log
until grep -q "$K" $C/pushc.log 2>/dev/null; do sleep 60; done
touch $C/STOPVK $C/STOPEACH; echo "$(date -u +%H:%M:%SZ) last scores pushed; scorer and pusher stopped" >> $C/start.log
