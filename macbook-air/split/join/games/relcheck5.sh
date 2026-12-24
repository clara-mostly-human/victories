#!/bin/zsh
# relcheck5.sh PROGRAM A B SEED GAMES: whole games of the real program over the ladder's messages, memory every 10 s, moves over 520 ms noted
cd /Users/me/Projects/victris/split/join/games
mkdir -p work5; o=rc5-$2-$4
VICTRIS_SIM=/Users/me/Projects/victris/split/join/w4/sim/arena-sim.mjs node duel-slow.mjs --a ../rel/$1 --a-playbooks $2.book.json --b ../rel/$1 --b-playbooks $3.book.json --games ${5:-2} --workers 1 --seed $4 --max-load 99 > $o.txt 2> $o.err &
p=$!
while kill -0 $p 2>/dev/null; do ps -Ao rss,pcpu,etime,command | grep "duel-[ab]" | grep -v "grep\|nice" | awk '{print $1/1024" MB", $2"%", $3, $6}' >> $o.log; echo -- >> $o.log; sleep 10; done
date >> $o.txt
