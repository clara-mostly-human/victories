#!/bin/zsh
# after the match that A has to win: the search against itself goes on, one game at a time
while kill -0 53923 2>/dev/null; do sleep 5; done
exec ./bin-matchgpu arena-21 /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4/arena-21.json /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4/arena-21.json 1000 150 1 1000:2w64f16 1000:2w64f16 out/mg/self1000.jsonl > out/mg/self1000b.txt 2>&1
