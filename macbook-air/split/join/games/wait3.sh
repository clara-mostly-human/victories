# wait3.sh SECONDS SERIES:SIDE...: after that many seconds the count of each series, what the solver did and how many turns it changed
cd /Users/me/Projects/victris/split/join/games
sleep $1; shift
for s in $@; do echo "== $s"; python3 -I both.py $s 2>/dev/null; grep -h "^SOLVER" out/${s%:*}-*.txt; grep -h "^CHANGED" out/${s%:*}-*.txt | wc -l; done; date
