#!/bin/zsh
./bin-same-join /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 150 50 60000 12 2w2048f512j1,2w1024f256j2 > out/sj/s2.txt 2> out/sj/s2.err
./bin-same-join /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 300 100 500000 14 2w2048f512j1 > out/sj/t2.txt 2> out/sj/t2.err
./bin-same-join /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 300 100 500000 14 2w2048f512 > out/sj/t3.txt 2> out/sj/t3.err
