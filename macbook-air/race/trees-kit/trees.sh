#!/bin/sh
# trees.sh REPO speed|match|both [GAMES]: a bot with 1 to 4 whole search trees side by side (tree_pv_flow_trees), for a Mac that is free.
# Starts no bot, uses no token, needs no network. REPO: a checkout of the commit named with the request. At most 5 GB of memory (the two bots of the match have 5 trees).
#   speed  about 6 minutes: new lines a move of 450 ms with 1, 2, 3 and 4 trees and several sizes of batches. -> trees-speed-HOST.txt
#   match  4 trees against 1, 450 ms a move each, one after the other, both with the scouts' playbook. About 7 minutes a game. -> trees-match-HOST.txt, a line a pair of games
# Both files are written in the folder it is started from. TREES, OUT, WAITING, FEWEST: the settings of the bot with several trees (4, 2, 1024, 256). ONE: FEWEST of the bot with one tree (512). MAPS: columns-21,pillars-21,arena-21.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$1" && pwd)/field-marshal; WHAT=${2:-speed}; GAMES=${3:-40}
HOST=${NAME:-air}; TO=$PWD
cd "$REPO" || exit 1
T=${CARGO_TARGET_DIR:-$REPO/target}
if [ "$WHAT" != match ]; then
  cargo build --release -p victris-gpusearch --example compare || exit 1
  S=$TO/trees-speed-$HOST.txt; : > "$S"
  export COMPARE_MODELS=$HERE/models COMPARE_STEP=9
  for w in ${WAYS:-g@450 g@450f512 g@450k2f256 g@450k3f256 g@450k4f256 g@450k2w1024f256 g@450k3w1024f256 g@450k4w1024f256 g@450k3w1024f128 g@450k3w1024f512 g@450k3w1024 g@450k3w1024f256h1 g@450k4w1024f256h1 g@450f512}; do
    for m in columns-21 pillars-21; do
      "$T/release/examples/compare" look "$HERE/nets" $m "$HERE/games-$m.txt" 3 12 $w 2>> "$TO/trees-speed-$HOST.err" | grep ^SAID | awk -v w=$w -v m=$m '{n+=$4; k+=$5; t+=$6; if ($6 > x) x=$6; b+=$13; c++} END {if (c) printf "%-20s %-11s %2d moves: %7.0f new lines a move, %7.0f kept, %5.0f batches, %5.0f ms, longest %5.0f ms\n", w, m, c, n/c, k/c, b/c, t/c, x; else print w, m, "NOTHING, see the .err file"}' | tee -a "$S"
    done
  done
fi
if [ "$WHAT" != speed ]; then
  cargo build --release -p marshal --bin arena || exit 1
  D=$(mktemp -d); mkdir "$D/one" "$D/many"
  for f in "$HERE"/nets/*.json; do ln -s "$f" "$D/one/"; ln -s "$f" "$D/many/"; done
  for f in "$HERE"/models/*; do ln -s "$f" "$D/many/"; done
  sed "s#@NETS@#$HERE/nets#g; s#@GPU@#$D/one#g; s#@TREES@#1#g; s#@OUT@#2#g; s#@WAITING@#2048#g; s#@FEWEST@#${ONE:-512}#g; s#@NAME@#one#g" "$HERE/book.json" > "$D/one.json"
  sed "s#@NETS@#$HERE/nets#g; s#@GPU@#$D/many#g; s#@TREES@#${TREES:-4}#g; s#@OUT@#${OUT:-2}#g; s#@WAITING@#${WAITING:-1024}#g; s#@FEWEST@#${FEWEST:-256}#g; s#@NAME@#many#g" "$HERE/book.json" > "$D/many.json"
  M=$TO/trees-match-$HOST.txt
  n=0; seed=${SEED:-1}
  while [ $n -lt "$GAMES" ]; do
    for m in $(echo "${MAPS:-columns-21,pillars-21,arena-21}" | tr , ' '); do
      [ $n -lt "$GAMES" ] || break
      echo "== $m seed $seed, $(date +%H:%M)" >> "$M"
      ARENA_MAPS=$m ARENA_THINK=1 "$T/release/arena" --pairs 1 --seed $seed --threads 1 --a "$D/many.json" --b "$D/one.json" >> "$M" 2>> "$TO/trees-match-$HOST.err"
      n=$((n + 2)); tail -4 "$M"
    done
    seed=$((seed + 1))
  done
fi
