#!/bin/sh
# handoff.sh (coordinator 20:54Z): arena-dm2 stops at n10 (finishrun stops its loop); then its 10 threads
# go to arena-um (3 -> 13, from um's next generation).
V=/Volumes/Projects/victris/data/az
until [ -s $V/scratch-adm2/arena-dm2/n10.json ] && ! pgrep -f "scratch-adm2/fogloop.sh" > /dev/null; do sleep 60; done
echo 13 > $V/scratch-aum/threads
echo "$(date -u +%H:%M:%SZ) arena-dm2 stopped at n10; arena-um threads 3 -> 13" >> $V/scratch-aum/start.log
echo "$(date -u +%H:%M:%SZ) loop stopped at n10; threads handed to arena-um" >> $V/scratch-adm2/start.log
