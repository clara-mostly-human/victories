# every.sh MINUTES GAMES SERIES:SIDE...: ends after that many minutes or games, then prints the count
cd /Users/me/Projects/victris/split/join/games
m=$1; g=$2; shift 2
for i in {1..$((m*6))}; do
  n=0; for s in $@; do n=$((n + $(cat out/${s%:*}-*.txt 2>/dev/null | grep -c GAME))); done
  (( n >= g )) && break
  sleep 10
done
python3 -I both.py $@; for s in $@; do echo "$s (A and B are the two programs in that order)"; python3 -I table.py out/${s%:*}-*(.L+0) | tail -n +4; done; date
