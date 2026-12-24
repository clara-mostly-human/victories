#!/bin/zsh
# v11-late.sh PID: when that has ended, v11 with the fix at the bots' priority, two searches at once, 4 rounds of 150 moves
R=/Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; cd $R
while kill -0 $1 2>/dev/null; do sleep 2; done
for r in 1 2 3 4; do
  echo "== plain 0 round $r at-34d1 $(date +%T) load $(sysctl -n vm.loadavg)"
  for c in 1 2; do perl -e 'alarm shift; exec @ARGV' 150 ./bin-late-at-34d1 $N 200 150 400000 2 2048 p0-at-34d1 > out/v11-$c.tmp 2>&1 & done; wait
  cat out/v11-1.tmp out/v11-2.tmp
done > out/v11.txt 2>&1
echo done >> out/v11.txt
