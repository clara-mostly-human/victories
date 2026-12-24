#!/bin/bash
# run.sh NAME LINES FIRST GAMES THREADS: play/NAME.json v today's columns bot (play/v17.json), LINES lines a move for both.
# Seeds FIRST to FIRST+GAMES-1, one start a game, in chunks of 16. One line of result a chunk in out/NAME-LINES.txt,
# to be added up (A = NAME). ARENA = the program (default: $HOME/searcher-kit/target/release/arena), see README.md.
set -e
here=$(cd "$(dirname "$0")" && pwd); w=${WORK:-$HOME/searcher-kit/work}; mkdir -p "$w/net" "$w/setups" "$here/out"
cp "$here/net/columns-21.json" "$w/net/"
gunzip -c "$here/../setups/columns-12hp.jsonl.gz" > "$w/setups/columns-21.jsonl"
for n in "$1" v17; do sed "s|@HERE@|$w|g; s|@LINES@|$2|g" "$here/play/$n.json" > "$w/$n-$2.json"; done
arena=${ARENA:-$HOME/searcher-kit/target/release/arena}
for ((s = $3; s < $3 + $4; s += 16)); do
  ARENA_MAPS=columns-21 ARENA_TWINS=0 ARENA_CLOCK=${CLOCK:-40} "$arena" --pairs 16 --seed $s --threads $5 --a "$w/$1-$2.json" --b "$w/v17-$2.json" > "$w/$1-$2.$s.log" 2> "$w/$1-$2.$s.err"
  grep "A scores" "$w/$1-$2.$s.log" | sed "s/^/$s /" | tee -a "$here/out/$1-$2.txt"
done
