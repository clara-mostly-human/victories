#!/bin/bash
# one to three GPU searches at once, each its own process (the author's gpu-search/several/run.sh), 883a0bd1e, nothing beside, its part `turns`, then two real-clock games; ended if the free memory falls under 20%
S=/Users/me/Projects/victris/scratch; O=$S/live/several-883a0bd1e-m1max; L=$S/live/several-memory.txt
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
part() {
  local p free
  PARTS=$1 bash $S/live/several/run.sh $S/live/src38/field-marshal $S/live/nets $O >> $S/live/several-printed.txt 2>&1 & p=$!
  while kill -0 $p 2> /dev/null; do
    free=$(memory_pressure | awk '/free percentage/ {gsub(/%/,"",$NF); print $NF}'); echo "$(date +%T) $1: free $free%" >> $L
    if [ "$free" -lt 20 ]; then echo "$(date +%T) LOW MEMORY ($free%): ended" >> $L; kill $p; wait $p; return 1; fi
    sleep 10
  done
  wait $p; echo "$(date +%T) $1 exit $?" >> $S/live/several-printed.txt
}
part turns || exit 1
# then two real-clock games on 761c5db66 (the fix), arena and columns, with every searched move noted
until grep -q '^exit arena' $S/live/build37.log; do sleep 1; done
cd $S/live/src37/field-marshal; O=$S/live/v12-run
{ echo "761c5db66, Apple M1 Max, $(date)"; uptime; } > $O/two-761c5db66.txt
ARENA_GAMES=0,3 ARENA_THINK=1 target/release/arena --pairs 1 --seed 2 --threads 1 --a $O/out/a.json --b $O/out/b.json >> $O/two-761c5db66.txt 2>&1; echo "exit $?" >> $O/two-761c5db66.txt
