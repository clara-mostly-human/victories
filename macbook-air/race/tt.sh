#!/bin/zsh
# tt.sh BIN TICKS FILE CPU TAG "ENV..." "ARGS": one timed run in the background's place, with the check against the CPU's answers
unsetopt bgnice; cd /Users/me/Projects/victris/race; B=$1 D=$2 F=$3 C=$4 T=$5
env ${=6} ./alike.sh $B $D $F $T ${=7} > runs/al_$T.txt 2>&1
echo "== $B $6 $7: $(grep real runs/al_$T.err | awk '{print $1}') s"; grep "ticks:" runs/al_$T.txt | cut -c1-60; python3 whens.py runs/al_$T.err | cut -c1-430; [ -s "$C" ] && python3 alvs.py $C runs/al_$T.jsonl | tail -1
