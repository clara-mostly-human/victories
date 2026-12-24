#!/bin/sh
R=/Volumes/Projects/victris; cd $R; D=data/az/store-fill; BIN=data/az/scratch-exact/grow3-bin/grow3-94ff5dcfe; PAUSE=$R/data/run/batch.pause
run() { # $1 out name, $2 spec
  while [ -e $PAUSE ]; do sleep 60; done
  echo "$(date -u +%H:%M:%SZ) start $1" >> $D/leave.log
  taskpolicy -b nice -n 15 $BIN --count-prints 3 --list $D/count-arena.txt --threads 2 --maxdist 6 --leave "$2" > $D/$1.jsonl 2> $D/$1.err &
  P=$!; echo $P > $D/leave.pid
  while kill -0 $P 2>/dev/null; do sleep 10; if [ -e $PAUSE ]; then kill $P; echo "$(date -u +%H:%M:%SZ) killed $1: batch.pause" >> $D/leave.log; return 1; fi; done
  echo "$(date -u +%H:%M:%SZ) end $1" >> $D/leave.log
}
until run count-arena-leave1 "none;shots;timers;hits;shots+timers;shots+timers+hits"; do sleep 60; done
until run count-arena-leave2 "all;tiles+wide+zone+pads+shots+frost+hits+power+clock+state;tiles+wide+zone+pads+frost+timers+hits+power+clock+state;tiles+wide+zone+pads+shots+frost+timers+power+clock+state;shots+frost+timers+hits+power+clock+state;tiles+wide+zone+pads+frost+power+clock+state"; do sleep 60; done
echo "$(date -u +%H:%M:%SZ) all done" >> $D/leave.log
