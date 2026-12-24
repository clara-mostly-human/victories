#!/bin/zsh
# frost-pairs.sh PID: when that has ended, speed of f7717c3da and 766477e88 at the same time, so both have the same load; 4 rounds, the order of starting changes
R=/Users/me/Projects/victris/split; cd $R; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4
while kill -0 $1 2>/dev/null; do sleep 1; done
for r in 1 2 3 4; do
  if (( r % 2 )); then o=(f771 7664); else o=(7664 f771); fi
  echo "== round $r $(date +%T) load $(sysctl -n vm.loadavg)"
  for v in $o; do perl -e 'alarm 120; exec @ARGV' ./bin-speed-at-$v $N 450 100 600000 20 2k0w2048n512t8h128 > out/pair-$v.tmp 2>&1 & done; wait
  for v in $o; do grep "new lines a move" out/pair-$v.tmp | sed "s/^/$v /"; done
done > out/frost-pairs.txt 2>&1
echo done >> out/frost-pairs.txt
