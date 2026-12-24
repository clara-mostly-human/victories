#!/bin/zsh
# after the timing runs of the whole-chip thread (over by 21:33), at the lowest priority
while [ $(date +%H%M%S) -lt 213250 ]; do sleep 1; done
cd /Users/me/Projects/victris/accel
nice -n 19 ./build2.sh > out/b2.txt 2>&1; echo "rc $?" >> out/b2.txt
nice -n 19 ./build4.sh > out/b4.txt 2>&1; echo "rc $?" >> out/b4.txt
nohup ./queue6.sh > out/queue6.log 2>&1 &
