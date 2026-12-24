#!/bin/zsh
# ab.sh BIN[,BIN_B] SHADERS_A SHADERS_B [rounds] [ticks]: two sets of shaders by turns on the 20 mixed positions one at a time (the Mac's speed changes with what else runs)
unsetopt bgnice; cd /Users/me/Projects/victris/race
export MOST=${MOST:-300}; [ -z "$ALL" ] && export SET=columns-21=$PWD/fixed/mix_columns-21.jsonl,pillars-21=$PWD/fixed/mix_pillars-21.jsonl
for i in $(seq ${4:-2}); do for v in A B; do
[ $v = A ] && export WAVE_METAL=$2 || export WAVE_METAL=$3
[ $v = A ] && export PLANS=${PLANS_A:-60} || export PLANS=60
[ $v = A ] && b=${1%,*} || b=${1#*,}
./one.sh $b ${5:-5} ab$v$i > /dev/null
python3 duo.py ab$v$i | tail -1 | cut -c1-400
done; done
