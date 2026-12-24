# thr.sh NAME BOOK FIRST COUNT: the turns in sight that BOOK's solver changes on our ladder games against songbird, and v11's own choice there
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=21
nice -n 5 ./hiddenworth16 v11.json,$2.json th-$1.jsonl $(sed -n "$3,$(($3+$4-1))p" lad2r.order) --changed 1 --judge 100000 --unseen 0 2> th-$1.log
