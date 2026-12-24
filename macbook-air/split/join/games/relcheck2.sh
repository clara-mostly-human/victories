# relcheck.sh PROGRAM BOOK SEED MAPGAMES: a pair of whole games of the real program over the ladder's messages, memory every 10 s, moves over 520 ms noted
cd /Users/me/Projects/victris/split/join/games
mkdir -p work2
VICTRIS_SIM=/Users/me/Projects/victris/split/join/w2/sim/arena-sim.mjs node duel-slow.mjs --a ../rel/$1 --a-playbooks $2.book.json --b ../rel/$1 --b-playbooks live12.book.json --games ${4:-2} --workers 1 --seed $3 --max-load 99 > rc-$2-$3.txt 2> rc-$2-$3.err &
p=$!
while kill -0 $p 2>/dev/null; do ps -Ao rss,pcpu,etime,command | grep "duel-[ab]" | grep -v "grep\|nice" | awk '{print $1/1024" MB", $2"%", $3, $6}' >> rc-$2-$3.log; echo -- >> rc-$2-$3.log; sleep 10; done
date >> rc-$2-$3.txt
