#!/bin/bash
# go.sh: training paused, solver away, the comparison alone on the GPU, then both on again (also when it fails or ends early)
S=/Users/me/Projects/victris/scratch; . $S/env.sh; Q=$S/seven/queue; K=$S/cmp/gpu-search/compare; say() { echo "$(date +%T) $*"; }
gpu() { for i in 1 2 3 4 5 6; do ioreg -r -d 1 -c IOAccelerator | grep -o '"Device Utilization %"=[0-9]*' | cut -d= -f2; sleep 1; done | tr '\n' ' '; }
free() { memory_pressure -Q | sed -n 's/.*percentage: //p'; }
back() { (cd $S/gsp1/gsp; ./run.sh go); cd $Q; echo 1 > most; [ $(pgrep -f 'work2.sh fast$' | wc -l) -eq 0 ] && ./more.sh 1; say "training and solver on again"; }
trap back EXIT
cd $Q; echo 0 > most; ./yield-some.sh 9; (cd $S/gsp1/gsp; ./run.sh pause); sleep 3
say "GPU busy % with the training paused: $(gpu); $(free) free"; ps -axo %cpu,rss,comm -r | awk 'NR<8 {printf "%s%% %d MB %s; ",$1,$2/1024,substr($0,index($0,$3))} END {print ""}'
cd $K/mac; ( while :; do sleep 5; f=$(free); l=$(sysctl -n kern.memorystatus_vm_pressure_level); echo "$(date +%T) $f level $l, cores of node and python $(ps -axo %cpu,comm | awk '/node|[Pp]ython/ {s+=$1} END {printf "%.1f",s/100}')"; [ ${f%\%} -lt 10 -o $l -ge 4 ] && { echo "too little memory: comparison ended"; pkill -f "$S/src-71a0/field-marshal/target/release/examples/compare"; }; done > ../../../watch.log ) & w=$!
say begin; sh ../mac-compare.sh $S/src-71a0; say end; kill $w
say "GPU busy % after it, training still paused: $(gpu)"
