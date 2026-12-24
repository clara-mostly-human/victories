#!/bin/bash
# logs.sh: keeps the training program's own log of every run as sent/ownplay-PID.log, since run.sh overwrites it at a new start
cd /Users/me/Projects/victris/scratch/gsp1
while :; do p=$(cat gsp/run/game 2>/dev/null); [ -n "$p" ] && kill -0 $p 2>/dev/null && cp gsp/run/game.log sent/ownplay-$p.log; [ -n "$q" ] && [ "$q" != "$p" ] && [ -s gsp/run/game.last.log ] && cp gsp/run/game.last.log sent/ownplay-$q-ended.log; q=$p; sleep 3; [ -e logs.stop ] && exit; done
