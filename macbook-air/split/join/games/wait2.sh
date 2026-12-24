# wait2.sh SECONDS SERIES:SIDE...: after that many seconds the count of each series, lines and the solver's depth
cd /Users/me/Projects/victris/split/join/games
sleep $1; shift
for s in $@; do echo "== $s"; python3 -I both.py $s 2>/dev/null; python3 -I table.py out/${s%:*}-*(.L+0) | tail -n +4; done; date
