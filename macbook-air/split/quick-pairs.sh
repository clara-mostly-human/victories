#!/bin/zsh
# whole searches, three batches out, the author's version and mine in turn; then the steps' times, once each a map
cd /Users/me/Projects/victris/split; rm -f out/pairs-*.txt out/quick-steps.txt
for i in {1..6}; do
  if (( i % 2 )); then a=(author quick); else a=(quick author); fi
  for w in $a; do ./bin-$w-speed /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 450 100 1000000 6 3 2>/dev/null >> out/pairs-$w.txt; done
done
echo DONE > out/pairs-done.txt
for m in arena-21 columns-21 pillars-21; do for w in author quick; do echo "== $m $w" >> out/quick-steps.txt; ./bin-$w-steps /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 $m 2>/dev/null >> out/quick-steps.txt; done; done
echo DONE >> out/quick-steps.txt
