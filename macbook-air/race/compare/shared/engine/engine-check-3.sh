#!/bin/sh
# engine-check-3.sh REPO PART: today's live search with its network read by the Neural Engine (`tree_pv_flow_engine`) beside others on the GPU, on the live machine.
# Starts no bot, uses no token, changes nothing outside the folder it is started from and REPO's build folder.
# REPO: a checkout of the commit named in the thread (claude/project-thread-xg7ap1), not the live bots' folder.
# PART: build        the programs (no GPU, any time)
#       values       the Neural Engine's answers and the GPU's, both against the processor's on some 10,000 positions a map, and that a search with
#                    either comes back after a silence: about a minute. "values off by at most", "shares by": below 0.01 for both
#       alone        one bot: on the GPU as the scouts have it, and on the Neural Engine with 3 and 4 batches out: with all it can have (0), one class below the
#                    live bots (1: a fast core only while none of them wants it), and on the slow cores alone (2): two and a half minutes. Each line says how much
#                    of the move the search was on a processor (less than 100% and no waiting: others took its core), and how much the Neural Engine's
#                    own two threads were
#       cores        one Neural Engine bot whose batches the slow cores make, so that the GPU has nothing to do with it (`tree_pv_flow_cores`): 5, 4 and 3 threads
#                    with the search on a slow core too (spare 2), and 4 with the search on a fast core while no live bot wants it (spare 1). Each with lines one by
#                    one, and with up to eight that go down as one (t8, `tree_pv_flow_together` 8): that costs the search's own core about a third less a line.
#                    Two minutes. "the GPU at work" must be 0%. "Its own threads": how long the threads were at work, all together; 400% are four cores
#       bots G E     G bots on the GPU and E on the Neural Engine, each a process of its own, all thinking at the same moments, which is the worst case: 40 s.
#                    Wanted: 2 0, 3 0, 2 1, 2 2, 2 3 and 0 3. Each has a store of 0.9 GB, as a scout: look that the memory is there for five beside what runs
# NETS: folder with arena-21.json, columns-21.json and pillars-21.json, 512x256. MODELS: their Neural Engine models, MAP.whole.v512.mlmodelc
# (ane-c220-p140 beside this script: for columns 220, pillars 140 and the scouts' open map network).
# SPARE=1 (what `bots` takes), 2 or 0: how far a Neural Engine bot leaves the fast cores to the others (`tree_pv_flow_spare` in the playbook).
# CORES=5 with `bots`: the Neural Engine bots have their batches made by so many threads on the slow cores (5h1: see `cores`), not by the GPU. SPARE=2 then.
# Live bots beside it take GPU time from everything here: say which played. Writes engine-check.txt in the folder it is started from, and
# engine-notes.txt with `alone` (some MB: what each batch waited for).
set -u
REPO=$(cd "$1" && pwd)/field-marshal; PART=$2; HOME_=$PWD; HERE=$(cd "$(dirname "$0")" && pwd)
: "${NETS:?the folder of the networks}"
MODELS=${MODELS:-$HERE/ane-c220-p140}
OUT=$HOME_/engine-check.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples; export GPUSEARCH_BUSY=1
GPU=${GPU:-2k1w2048n512}; CORES=${CORES:-}; if [ -n "$CORES" ]; then ENGINE=${ENGINE:-4k1w2048n512t8}; else ENGINE=${ENGINE:-3k1w2048n512}; fi
cd "$REPO" || exit 1
{ echo; echo "== $PART ${3:-} ${4:-}"; git log -1 --format='%h %s'; date; uptime; } >> "$OUT" 2>&1
# of a line of `speed`: the lines a move, the fewest, and what the core waited
short() { sed -E 's/ on top of.*the core waits ([0-9]+)%( and is on a processor for ([0-9]+)%)?.*, ([0-9.-]+) at most;.*/; the core waits \1%, on a processor \3%; latest \4 ms over time/; s/; held back.*//' | grep "new lines a move\|at work\|begins\|Neural Engine"; }
case $PART in
build)  nice cargo build --release -p marshal >> "$OUT" 2>&1 && nice cargo build --release -p victris-gpusearch --example speed >> "$OUT" 2>&1 \
          && nice cargo test --release -p victris-gpusearch --test metal --no-run >> "$OUT" 2>&1; bad=$?; echo "exit $bad" | tee -a "$OUT"; exit $bad ;;
values) GPUSEARCH_NETS=$NETS GPUSEARCH_MODELS=$MODELS cargo test --release -p victris-gpusearch --test metal -- --nocapture > "$OUT.values" 2>&1; bad=$?
        cat "$OUT.values" >> "$OUT"; echo "exit $bad" >> "$OUT"; grep "side by side\|Neural Engine\|values off\|panicked\|test result" "$OUT.values"; rm -f "$OUT.values"; exit $bad ;;
alone)  : > "$HOME_/engine-notes.txt"; export GPUSEARCH_NOTES=$HOME_/engine-notes.txt
        "$BIN/speed" "$NETS" 450 100 800000 8 $GPU > "$OUT.1" 2>&1
        GPUSEARCH_MODELS=$MODELS "$BIN/speed" "$NETS" 450 100 800000 8 3k1w2048n512,4k1w2048n512 > "$OUT.2" 2>&1
        for w in 1 2; do GPUSEARCH_SPARE=$w GPUSEARCH_MODELS=$MODELS "$BIN/speed" "$NETS" 450 100 800000 8 3k1w2048n512,4k1w2048n512 > "$OUT.s$w" 2>&1; done
        for f in 1 2 s1 s2; do { echo "-- $f"; cat "$OUT.$f"; } >> "$OUT"; done
        for f in 1 2 s1 s2; do case $f in 1) echo "on the GPU:" ;; 2) echo "on the Neural Engine:" ;; *) echo "on the Neural Engine, spare ${f#s}:" ;; esac; short < "$OUT.$f"; rm -f "$OUT.$f"; done ;;
cores)  for c in 5h2.2 4h2.2 3h2.2 4h2.1; do
          GPUSEARCH_CORES=${c%.*} GPUSEARCH_SPARE=${c#*.} GPUSEARCH_MODELS=$MODELS "$BIN/speed" "$NETS" 450 100 800000 6 4k1w2048n512,4k1w2048n512t8 > "$OUT.c" 2>&1
          { echo "-- cores ${c%.*}, spare ${c#*.}"; cat "$OUT.c"; } >> "$OUT"; echo "slow cores make the batches, ${c%.*}, spare ${c#*.}:"; short < "$OUT.c"; rm -f "$OUT.c"; done ;;
bots)   G=$3; E=$4; export GPUSEARCH_FROM=$(($(date +%s) + 14)); k=0
        while [ $k -lt $((G + E)) ]; do
          if [ $k -lt "$G" ]; then "$BIN/speed" "$NETS" 450 100 800000 10 $GPU > "$OUT.$k" 2>&1 &
          else [ -n "$CORES" ] && export GPUSEARCH_CORES="$CORES"
               GPUSEARCH_SPARE=${SPARE:-1} GPUSEARCH_MODELS=$MODELS "$BIN/speed" "$NETS" 450 100 800000 10 $ENGINE > "$OUT.$k" 2>&1 &
               unset GPUSEARCH_CORES; fi
          k=$((k + 1))
        done; wait; k=0
        while [ $k -lt $((G + E)) ]; do
          [ $k -lt "$G" ] && what="on the GPU" || what="on the Neural Engine"
          { echo "-- bot $((k + 1)), $what"; cat "$OUT.$k"; } >> "$OUT"; echo "bot $((k + 1)), $what:"; short < "$OUT.$k"; rm -f "$OUT.$k"; k=$((k + 1))
        done; uptime | tee -a "$OUT" ;;
*)      echo "no part $PART"; exit 1 ;;
esac
