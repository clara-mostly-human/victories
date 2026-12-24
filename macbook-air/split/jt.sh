#!/bin/zsh
# the release's store and mine by turns in today's tree
for r in 1 2 3 4; do for b in auth keep; do
  ./bin-${b}join /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 300 100 500000 12 2w2048f512 > out/sj/p-$b$r.txt 2> out/sj/p-$b$r.err
done; done
