#!/bin/sh
# The learning loop on the Mac, as batch work: one generation at a time, the maps in turn.
#
#   taskpolicy -b nice -n 15 sh data/az/loop.sh > data/az/run.log 2>&1 &
#
# What to run is read again from data/az/plan.txt before every generation, so the plan can be
# changed while the loop runs. One line a map (a line starting with # is skipped):
#
#     MAP LINES GAMES REF [extra azgen options]
#     arena-21 800 400 -
#
# The next generation g of a map is the highest n<g>.json in data/az/<map>/ plus one. The
# network n<g-1>.json plays itself (GAMES games, LINES lines a tick), n<g>.json is trained from
# it on the last five generations' games, and then, when REF is a number, plays generation REF
# (100 games at 800 lines, started from saved positions, book g0-6.az). With REF - there is no
# such game: until Nov 22 2026 14:50Z every new network also played generation 0, and the two
# checks took half of every generation (18 of 35 minutes on one thread) for a result good to
# +-9.5 points. New networks are checked in the cloud instead (400 games, and at 3,200 lines).
# Everything for a map is in data/az/<map>/; its log is data/az/<map>/loop.log.
#
# Real games: when data/az/<map>/real.az is there (written by azreal: every position of real
# ladder games with the real result and no turn shares), every generation is trained on it as
# well. It teaches the value only, what a position was worth against the real field; the moves
# are still taught by self-play alone. Take the file away and the loop is pure self-play again.
# When data/az/<map>/real-hold.az is there (real games kept out of real.az), every new network
# is checked on it with azvalue: two lines in loop.log, the whole table in value<g>.log.
#
# New source: when data/az/src.tgz is newer than the programs in data/az/bin, it is unpacked
# into data/az/src and built before the next generation, at the same low priority. If the
# build fails the old programs stay in use and data/az/build.log says why.
#
# A new loop.sh: the loop starts it in its own place (same process, same priority, same
# run.log) before the next generation, once it is newer than the one running and reads as a
# whole script. The script is read whole before anything runs, so writing over it is safe.
#
# Training options for one map: the first line of data/az/<map>/train.opts, when that file is
# there, is added to that map's aztrain line (for example --widen: the network gets the walls
# three tiles from the opponent as inputs; such a network does not load in programs built
# before Nov 22 2026 05:37Z). Take the file away and the line is as before.
#
# Threads: 4, or the number in data/az/threads when that file is there (read before every
# generation), so the loop can be made lighter while the Mac is busy.
#
# Live bots come first: every step is stopped while data/run/batch.pause exists (the fleet's
# load guard writes it), and carries on when it is gone. Stop the loop with: touch data/az/STOP
# (it stops before the next generation; the step that is running finishes first).
main() {
A=$HOME/Projects/victris/data/az
PAUSE=$HOME/Projects/victris/data/run/batch.pause
B=$A/bin
T=${THREADS:-4}
PATH=$HOME/.cargo/bin:$PATH; export PATH
touch $A/.loop.started
echo "$(date -u +%H:%M:%SZ) loop.sh started (process $$)"

while :; do
  ran=0
  n=$(grep -c "" $A/plan.txt 2>/dev/null || echo 0)
  i=1
  while [ $i -le ${n:-0} ]; do
    [ -e $A/STOP ] && { echo "stopped by data/az/STOP at $(date -u +%H:%M:%SZ)"; exit 0; }
    renew
    line=$(sed -n "${i}p" $A/plan.txt)
    i=$((i+1))
    case "$line" in ''|'#'*) continue ;; esac
    build
    [ -x $B/azgen ] || { echo "no programs in data/az/bin yet"; continue; }
    set -- $line
    [ $# -ge 4 ] || continue
    map=$1; iters=$2; games=$3; ref=$4; shift 4
    generation $map $iters $games $ref "$*" && ran=1
  done
  [ -e $A/STOP ] && { echo "stopped by data/az/STOP at $(date -u +%H:%M:%SZ)"; exit 0; }
  # nothing could run (no plan, or every map failed): wait rather than spin
  [ $ran -eq 1 ] || sleep 60
done
}

# Runs one command line (given as a string) and keeps it stopped while the pause file exists.
step() {
  sh -c "exec $1" < /dev/null &
  pid=$!
  while kill -0 $pid 2>/dev/null; do
    if [ -e "$PAUSE" ]; then kill -STOP $pid 2>/dev/null; else kill -CONT $pid 2>/dev/null; fi
    sleep 5
  done
  wait $pid
}

# Starts a newer loop.sh in this one's place.
renew() {
  [ $A/loop.sh -nt $A/.loop.started ] || return 0
  if sh -n $A/loop.sh 2>/dev/null; then
    echo "$(date -u +%H:%M:%SZ) a new loop.sh: starting it"
    exec sh $A/loop.sh
  fi
  echo "$(date -u +%H:%M:%SZ) a new loop.sh does not read as a script; the old one carries on"
  touch $A/.loop.started
}

build() {
  [ -s $A/src.tgz ] || return 0
  [ -e $B/.built ] && [ ! $A/src.tgz -nt $B/.built ] && return 0
  echo "$(date -u +%H:%M:%SZ) new source: building"
  rm -rf $A/src.new; mkdir -p $A/src.new $B
  tar -xzf $A/src.tgz -C $A/src.new || { echo "src.tgz did not unpack"; touch $B/.built; return 1; }
  step "env CARGO_TARGET_DIR=$A/target cargo build --release --manifest-path $A/src.new/field-marshal/Cargo.toml -p victris-engine --bin azgen --bin aztrain --bin azmatch --bin azvalue --bin azreal > $A/build.log 2>&1"
  ok=$?
  touch $B/.built
  R=$A/target/release
  if [ $ok -eq 0 ] && [ -x $R/azgen ] && [ -x $R/aztrain ] && [ -x $R/azmatch ]; then
    for b in azgen aztrain azmatch azvalue azreal; do [ -x $R/$b ] && cp $R/$b $B/$b.new && mv $B/$b.new $B/$b; done
    rm -rf $A/src; mv $A/src.new $A/src
    echo "$(date -u +%H:%M:%SZ) built"
  else
    echo "$(date -u +%H:%M:%SZ) the build failed (data/az/build.log); the old programs stay in use"
    return 1
  fi
}

generation() {
  map=$1; iters=$2; games=$3; ref=$4; extra=$5
  D=$A/$map
  cd $D || return 1
  p=$(ls n*.json 2>/dev/null | sed 's/^n//; s/\.json$//' | grep -E '^[0-9]+$' | sort -n | tail -1)
  [ -n "$p" ] && [ -s n$p.json ] && [ -s g0-6.az ] || { echo "$map: no network or no book here, skipped" >> loop.log; return 1; }
  g=$((p+1))
  T=${THREADS:-4}
  [ -s $A/threads ] && T=$(head -1 $A/threads | tr -cd 0-9)
  [ -n "$T" ] && [ "$T" -ge 1 ] || T=4
  real=""
  [ -s real.az ] && real=" real.az"
  topts=""
  [ -s train.opts ] && topts=$(head -1 train.opts | tr -cd 'a-zA-Z0-9 .=-')
  echo "$(date -u +%H:%M:%SZ) $map generation $g: $games games at $iters lines $extra${real:+, taught real results too}${topts:+, training with $topts}, $T threads"
  if [ ! -s g$g.done ]; then
    step "$B/azgen --map $map --net n$p.json --iters $iters --games $games --seed $((2000+g)) --threads $T $extra --out g$g.az >> loop.log 2>&1" && [ -s g$g.az ] && echo "$iters $games $extra" > g$g.done
  fi
  [ -s g$g.done ] || { echo "$map: generation $g self-play failed" >> loop.log; return 1; }
  files=""
  k=$g
  while [ $k -ge 1 ] && [ $k -gt $((g-5)) ]; do [ -s g$k.az ] && files="$files g$k.az"; k=$((k-1)); done
  if [ $g -le 4 ]; then files="$files g0-1.az g0-2.az g0-3.az g0-4.az g0-5.az g0-6.az"; fi
  files="$files$real"
  step "$B/aztrain --map $map --init n$p.json --out n$g.tmp --data $files --epochs 3 --batch 256 --lr 0.001 --eps 0.0001 --threads $T $topts > train$g.log 2>&1"
  [ -s n$g.tmp ] || { echo "$map: generation $g training failed" >> loop.log; return 1; }
  grep -E "held out" train$g.log | tail -1 | sed "s/^/gen $g train${real:+ (with real results)}: /" >> loop.log
  if [ -x $B/azvalue ] && [ -s real-hold.az ]; then
    $B/azvalue --net n$g.tmp --az real-hold.az > value$g.log 2>&1
    grep -E "^azvalue|other: dash and repulsor ready" value$g.log | sed "s/^ */gen $g on real games kept out: /" >> loop.log
  fi
  for r in $ref; do
    case $r in ''|*[!0-9]*) continue ;; esac
    [ -s n$r.json ] || continue
    step "$B/azmatch --map $map --a pv:n$g.tmp:800 --b pv:n$r.json:800 --games 100 --seed $((900+r)) --threads $T --book g0-6.az > match.tmp 2>&1"
    sed "s/^/gen $g vs gen $r, from saved positions: /; s/n$g\.tmp/n$g.json/" match.tmp >> loop.log
  done
  mv n$g.tmp n$g.json
  echo "GEN $g DONE $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> loop.log
}

main "$@"; exit
