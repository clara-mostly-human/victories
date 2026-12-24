# saved.sh: a pair of games with the saving on, one at a time, every 200th key with its whole position, for workcheck
cd /Users/me/Projects/victris/split/join/games
while pgrep -x arena-j > /dev/null; do sleep 1; done
mv stop stop.$(date +%H%M%S)
export ARENA_THINK=1 ARENA_CHANGED=1 VICTRIS_STORE_BITS=22 VICTRIS_WORKED_WHOLE=2000
ARENA_MAPS=columns-21 ./arena-m --pairs 1 --seed 401 --threads 1 --a v12.json --b hid3s.json > saved1.txt 2> saved1.err
date >> saved1.txt
