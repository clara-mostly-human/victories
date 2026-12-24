#!/bin/bash
# core.sh: steps and core of 7316523 on the GPU right after gsp12's sweep; ends at a macOS warning of over a second
S=/Users/me/Projects/victris/scratch; . $S/env.sh; cd $S/src-7316/field-marshal || exit 1; N=$S/gsp11/nets; X=target/release/examples; say() { echo "$(date +%T) $*"; }
until grep -q 'gsp12 measured' $S/cmp/twelve.out; do sleep 1; done; until grep -q 'Finished\|^error' ../build.out; do sleep 1; done
for a in "steps $N pillars-21" "core $N 6 4 pillars-21" "core $N 100 4 pillars-21"; do set -- $a; b=$1; shift; echo "== $(date +%T) $b NETS ${*:2}"; $X/$b "$@" 2>&1 & t=$!; w=0; m=0
  while kill -0 $t 2>/dev/null; do sleep .5; [ $(sysctl -n kern.memorystatus_vm_pressure_level) -gt 1 ] && w=$((w+1)) || w=0; r=$(ps -o rss= -p $t); [ ${r:-0} -gt $m ] && m=$r; [ $w -ge 3 ] && { say "macOS warns: ends"; kill $t; }; done; wait $t; echo "exit $?, at most $((m/1024)) MB"; done; say "core.sh over"
