#!/bin/sh
# trees.sh REPO speed|match|grade [GAMES]: a bot with 1 to 4 whole search trees side by side (tree_pv_flow_trees), for a Mac that is free.
# Starts no bot, uses no token, needs no network. REPO: a checkout of the commit named with the request. At most 5 GB of memory (the two bots of the match have 3 trees).
#   speed  about 6 minutes: new lines a move of 450 ms with 1, 2, 3 and 4 trees and several sizes of batches. -> trees-speed-HOST.txt
#   match  2 trees against 1, 450 ms a move each, one after the other, both with the scouts' playbook. About 7 minutes a game. -> trees-match-HOST.txt, a line a pair of games
#   COUNT="1200000 900000" before `match`: the same by counted lines, so many a move for the bot with several trees and for the other one, on a Mac that has other things to
#          do too, or two of them at once (give each its own SEED=1, SEED=101 and NAME=).
#   grade  what each of WAYS says of up to 160 fixed positions, by counted lines, beside a much longer search as the judge. -> trees-grade-MAP-HOST.txt. At most 4 GB.
#          MINUTES=18: it ends by itself after so long. COPY=FOLDER: the files are copied there after every round of 20 positions. `grade 0` only builds.
#          It goes on where it was when it is started again.
# All files are written in the folder it is started from. TREES, OUT, WAITING, FEWEST: the settings of the bot with several trees (2, 2, 1024, 512), TELL: how often the trees tell each other (0). ONE: FEWEST of the bot with one tree (512). MAPS: columns-21,pillars-21,arena-21.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$1" && pwd)/field-marshal; WHAT=${2:-speed}; GAMES=${3:-40}
HOST=${NAME:-air}; TO=$PWD
cd "$REPO" || exit 1
T=${CARGO_TARGET_DIR:-$REPO/target}
if [ "$WHAT" = speed ]; then
  cargo build --release -p victris-gpusearch --example compare || exit 1
  S=$TO/trees-speed-$HOST.txt; : > "$S"
  export COMPARE_MODELS=$HERE/models COMPARE_STEP=9
  for w in ${WAYS:-g@450 g@450f512 g@450k2f256 g@450k3f256 g@450k4f256 g@450k2w1024f256 g@450k3w1024f256 g@450k4w1024f256 g@450k3w1024f128 g@450k3w1024f512 g@450k3w1024 g@450k3w1024f256h1 g@450k4w1024f256h1 g@450f512}; do
    for m in columns-21 pillars-21; do
      "$T/release/examples/compare" look "$HERE/nets" $m "$HERE/games-$m.txt" 3 12 $w 2>> "$TO/trees-speed-$HOST.err" | grep ^SAID | awk -v w=$w -v m=$m '{n+=$4; k+=$5; t+=$6; if ($6 > x) x=$6; b+=$13; c++} END {if (c) printf "%-20s %-11s %2d moves: %7.0f new lines a move, %7.0f kept, %5.0f batches, %5.0f ms, longest %5.0f ms\n", w, m, c, n/c, k/c, b/c, t/c, x; else print w, m, "NOTHING, see the .err file"}' | tee -a "$S"
    done
  done
fi
if [ "$WHAT" = match ]; then
  cargo build --release -p marshal --bin arena || exit 1
  D=$(mktemp -d); mkdir "$D/one" "$D/many"
  for f in "$HERE"/nets/*.json; do ln -s "$f" "$D/one/"; ln -s "$f" "$D/many/"; done
  for f in "$HERE"/models/*; do ln -s "$f" "$D/many/"; done
  sed "s#@NETS@#$HERE/nets#g; s#@GPU@#$D/one#g; s#@TREES@#1#g; s#@NODES@#2000000#g; s#@OUT@#2#g; s#@WAITING@#2048#g; s#@FEWEST@#${ONE:-512}#g; s#@TELL@#0#g; s#@NAME@#one#g" "$HERE/book.json" > "$D/one.json"
  sed "s#@NETS@#$HERE/nets#g; s#@GPU@#$D/many#g; s#@TREES@#${TREES:-2}#g; s#@NODES@#$((2000000 / ${TREES:-2}))#g; s#@OUT@#${OUT:-2}#g; s#@WAITING@#${WAITING:-1024}#g; s#@FEWEST@#${FEWEST:-512}#g; s#@TELL@#${TELL:-0}#g; s#@NAME@#many#g" "$HERE/book.json" > "$D/many.json"
  if [ -n "${COUNT:-}" ]; then
    set -- $COUNT
    sed -i.bak "s#\"tree_ms\": 450#\"tree_ms\": 5000, \"hard_ms\": 60000, \"tree_iters\": $1#" "$D/many.json"
    sed -i.bak "s#\"tree_ms\": 450#\"tree_ms\": 5000, \"hard_ms\": 60000, \"tree_iters\": $2#" "$D/one.json"
    export ARENA_CLOCK=20
  fi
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
if [ "$WHAT" = grade ]; then
  cargo build --release -p victris-gpusearch --example compare || exit 1
  [ "$GAMES" = 0 ] && exit
  # (rounds of 10 positions a map for all ways, so that what is there when the time is up can be used)
  end=$(($(date +%s) + ${MINUTES:-600} * 60))
  for r in 1 11 21 31 41 51 61 71; do
    for w in ${WAYS:-g3000000i0r2800q1 g900000i0t8f512r2000 g1200000k2w1024i0t8f512r1000 g1200000k2v24w1024i0t8f512r1000 g560000i0r2000}; do
      for m in columns-21 pillars-21; do
        F=$TO/trees-grade-$m-$HOST.txt; touch "$F"
        grep -q "^DONE $w $r " "$F" && continue
        [ "$(date +%s)" -lt $end ] || break 3
        COMPARE_ONLY="$(cut -d' ' -f$r-$((r + 9)) "$HERE/places-$m.txt")" "$T/release/examples/compare" look "$HERE/nets" $m "$HERE/games-$m.txt" 0 999 $w > "$TO/part-$HOST" 2>> "$TO/trees-grade-$HOST.err" || { tail -3 "$TO/trees-grade-$HOST.err"; exit 1; }
        grep "^SAID\|^PLACE " "$TO/part-$HOST" >> "$F"; echo "DONE $w $r $(date +%H:%M:%S)" >> "$F"
        echo "$w $m: $(grep -c "^SAID [0-9]* $w " "$F") positions, $(date +%H:%M:%S)"
      done
    done
    [ -n "${COPY:-}" ] && cp "$TO"/trees-grade-*-"$HOST".txt "$COPY/"
  done
  [ -n "${COPY:-}" ] && cp "$TO"/trees-grade-*-"$HOST".txt "$COPY/"
  rm -f "$TO/part-$HOST"
fi
