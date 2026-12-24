#!/bin/zsh
# mg-speed.sh: matchgpu at live size for two minutes each with 1, 2 and 4 cores
setopt NO_BG_NICE; cd /Users/me/Projects/victris/split; A=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4/arena-21.json; W=142000:2w2048f512
for t in 1 2 4; do echo "== $t cores, load before $(sysctl -n vm.loadavg)"; SECONDS=120 ./bin-matchgpu arena-21 $A $A 0 50 $t $W $W out/mg/two$t.jsonl 2> out/mg/two$t.err; done; echo DONE
