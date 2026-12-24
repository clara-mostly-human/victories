#!/bin/zsh
# lay2.sh BIN SHADERS_A SHADERS_B KERNEL... : ms by kernel and layer of the 5-tick solve of all 59 (100 waves), by turns
unsetopt bgnice; cd /Users/me/Projects/victris/race; b=$1; A=$2; B=$3; shift 3
export VLAST_RUNS=1 VLAST_PROF=1 WAVE_THREADS=6 NODES=1.8 LASTS=0.8 PLANS=220 TURNS=60 CELLS=45 MOST=${MOST:-100}
for i in 1 2; do for v in A B; do [ $v = A ] && export WAVE_METAL=$A || export WAVE_METAL=$B
CHECK=0 ./fix.sh $b 5 59 ly$v$i > /dev/null 2>&1; echo "$v$i $(python3 layers.py ly$v$i 60 | grep "^all\|${(j:\|:)@}")"; done; done
