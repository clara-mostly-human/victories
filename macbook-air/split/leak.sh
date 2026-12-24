#!/bin/zsh
# leak.sh COMMIT ..: runs each commit's `speed` at the same time for three minutes; every 10 s the footprint of each, in out/leak-COMMIT.txt
setopt NO_BG_NICE
S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split; N=$S/kit4/x/gpu-search-kit4
typeset -A P
for c in "$@"; do
  X=$S/target-$c/release/examples/speed
  cd $S/at-$c/field-marshal/crates/gpusearch; $X $N 180 20 200000 100 3 > $R/out/speed-$c.txt 2>&1 & P[$c]=$!; : > $R/out/leak-$c.txt
done
b=$SECONDS
while :; do
  any=
  for c in "$@"; do kill -0 $P[$c] 2>/dev/null && { any=1; echo "$((SECONDS-b)) $(footprint $P[$c] 2>/dev/null | grep -m1 -o 'Footprint: [0-9.]* [KMG]B')" >> $R/out/leak-$c.txt; }; done
  [ -z "$any" ] && break; sleep 6
done
echo done > $R/out/leak-done.txt
