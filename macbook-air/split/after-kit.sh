#!/bin/zsh
# after the kit: the forced slow clearing on v12 with the fix, v11 with the fix and v12 without; then the runs with two searches at once
R=/Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; cd $R
until [ $(cat out/several-2/table.txt 2>/dev/null | grep "^== hand-overs" | wc -l) -ge 2 ]; do sleep 2; done
sleep 3
for i in 1 2; do for at in move count; do for v in old39 at-761c at-34d1; do
  [ $v = old39 ] && [ $at = count ] && continue
  echo "== $v slow while: $at, round $i"; STALL=150 STALL_AT=$at LATE_ALL=1 GPUSEARCH_AHEAD=12 perl -e 'alarm 40; exec @ARGV' ./bin-late-$v $N 200 40 300000 2 2048 $v-$at
done; done; done > out/forced.txt 2>&1
echo done >> out/forced.txt
for plain in 1 0; do for r in 1 2 3 4; do for w in at-761c:0 old39:12 at-761c:12; do
  v=${w%%:*}; h=${w##*:}
  [ $plain = 0 ] && [ $v = old39 ] && continue
  echo "== plain $plain round $r $v ahead $h $(date +%T) load $(sysctl -n vm.loadavg)"
  for c in 1 2; do
    if [ $plain = 1 ]; then LATE_PLAIN=1 GPUSEARCH_AHEAD=$h perl -e 'alarm shift; exec @ARGV' 150 ./bin-late-$v $N 200 150 400000 2 2048 p$plain-$v-h$h > out/again-$c.tmp 2>&1 &
    else GPUSEARCH_AHEAD=$h perl -e 'alarm shift; exec @ARGV' 150 ./bin-late-$v $N 200 150 400000 2 2048 p$plain-$v-h$h > out/again-$c.tmp 2>&1 & fi
  done; wait
  cat out/again-1.tmp out/again-2.tmp
done; done; done > out/again.txt 2>&1
echo done >> out/again.txt
# last the rule for a bot that only waits, at 883a0bd1e
S=/private/tmp/claude-502/s/540789133633/scratchpad
PARTS=turns BUILT=1 SPEED=$R/bin-speed-883a LEAD=35 bash $S/several-new/run.sh $S/at-883a/field-marshal $N $R/out/turns-rule 20 600000
