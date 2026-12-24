#!/bin/bash
# self-play lessons for the open map (arena-21, the untaught big network, 3,200 lines a position, plain searches): 3 minutes with
# 256 games on 4 threads, 3 minutes with 768 on 8, then the faster of the two goes on in lessons-arena from game 34000000
cd "$(dirname "$0")"
try() { # threads, games, first number: lines a second, the middle of what the last two minutes said
  rm -rf try-$1x$2; MEM=12 ./batchplay lessons arena-21 nets/arena-start.json try-$1x$2 $1 $2 3200 $3 0.0515 > try-$1x$2.log 2>&1
  grep -o '[0-9]*k lines a second' try-$1x$2.log | tail -2 | tr -d 'k a-z' | sort -n | tail -1
}
a=$(try 4 256 34800000); b=$(try 8 768 34900000)
echo "$(date +%T) 4 threads, 256 games: ${a}k lines a second, $(tail -1 try-4x256.log | cut -d, -f1); 8 threads, 768 games: ${b}k, $(tail -1 try-8x768.log | cut -d, -f1)"
if [ "$b" -gt $((a * 13 / 10)) ]; then w="8 768"; else w="4 256"; fi
echo "$(date +%T) going on with $w"
MEM=12 ./batchplay lessons arena-21 nets/arena-start.json lessons-arena $w 3200 34000000 ${1:-5} > lessons-arena.log 2>&1
echo "$(date +%T) ended"
