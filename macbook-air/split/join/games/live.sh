# live.sh NAME BOOKS FIRST COUNT: playbooks go through ladder games, each with its own picture, every hidden turn weighed -> live-NAME.jsonl
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=22
nice -n 5 ./hiddenworth19 $2 live-$1.jsonl $(sed -n "$3,$(($3+$4-1))p" lad2r.order) --live 1 --every 1 --ticks 4 --ms 500 --judge 100000 2> live-$1.log
