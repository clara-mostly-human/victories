#!/bin/zsh
# two.sh BIN[,BIN_B] SHADERS_A SHADERS_B [rounds] [ticks] [N]: by turns, all test positions N together: when so many were solved (when.py)
unsetopt bgnice; cd /Users/me/Projects/victris/race
export WAVE_THREADS=${WAVE_THREADS:-6} NODES=${NODES:-1.8} LASTS=${LASTS:-0.8} PLANS=${PLANS:-220} TURNS=${TURNS:-60} CELLS=${CELLS:-45} MOST=${MOST:-150}
for i in $(seq ${4:-2}); do for v in A B; do
[ $v = A ] && export WAVE_METAL=$2 || export WAVE_METAL=$3
[ $v = A ] && b=${1%,*} || b=${1#*,}
./all.sh $b ${5:-5} ${6:-59} tw$v$i | grep -v " 0 wrong"
done; done
python3 when.py $(for i in $(seq ${4:-2}); do echo twA$i twB$i; done) | sort -k2,2n -k1,1
