#!/bin/sh
# startwc.sh (coordinator 00:57Z): once gate 8 set 900000 has started, start arena-w and arena-c (3 threads each),
# set arena-um to 3 threads, and pause arena-x by SIGSTOP at its next generation boundary.
V=/Volumes/Projects/victris/data/az; S=$V/scratch-size
until grep -q "gate 8 set 900000 started\|gate 8 not started" $S/size.log; do sleep 20; done
echo 3 > $V/scratch-aum/threads
cd /Volumes/Projects/victris
for r in w c; do D=$V/scratch-a$r
  NOBASE=1 AZ=$D BIN=$V/scratch-fm/bin LIVE=$D/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $D/fogloop.sh > $D/run.log 2>&1 < /dev/null &
  nohup sh $V/scratch/pusheach.sh $D arena-$r $r 1 10 > $D/pusheach.out 2>&1 < /dev/null &
  nohup sh $V/scratch/vkd.sh $D arena-$r arena-$r@G@ "3 5 10" > $D/vkd.log 2>&1 < /dev/null &
  nohup sh $V/scratch/finishrun2.sh $D arena-$r 10 arena-${r}10-vlive > $D/finishrun.out 2>&1 < /dev/null &
  echo "$(date -u +%H:%M:%SZ) arena-$r started on 3 threads" >> $D/start.log
done
echo "$(date -u +%H:%M:%SZ) arena-w and arena-c started (3 threads each); arena-um threads -> 3" >> $S/size.log
X=$V/scratch-ax; n=$(grep -c "generation .* done" $X/run.log)
until [ $(grep -c "generation .* done" $X/run.log) -gt $n ]; do sleep 15; done
LP=$(pgrep -f "scratch-ax/fogloop.sh"); kill -STOP $LP; sleep 6; K=$(ps -axo pid,ppid | awk -v p=$LP '$2==p {print $1}' | tr '\n' ' '); kill -STOP $K
echo "$(date -u +%H:%M:%SZ) paused by SIGSTOP at the generation boundary after '$(tail -1 $X/run.log)' (coordinator 00:57Z): loop $LP children $K; resume kill -CONT $K $LP" >> $X/start.log
echo "$(date -u +%H:%M:%SZ) arena-x paused after $(tail -1 $X/run.log | cut -c11-): loop $LP children $K" >> $S/size.log
