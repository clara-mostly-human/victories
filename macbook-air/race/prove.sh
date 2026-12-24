#!/bin/zsh
# prove.sh BIN TICKS GAME_TICK R N [args]: solves that position of the fixed set in waves, then up to N of the positions met with R ticks to go (0: any)
# again on the CPU: is every floor a floor and every ceiling a ceiling?
unsetopt bgnice; cd /Users/me/Projects/victris/race; B=$1; D=$2; K=$3; R=$4; N=$5; shift 5
rm -f runs/prove.jsonl; WAVE_PROVE=$PWD/runs/prove.jsonl:$R:$N ./pick.sh $B $D $K $@
MAP=$(python3 - $K <<'P'
import json,sys
g,t=sys.argv[1].rsplit('_',1)
for l in open('fixed/fixed60.jsonl'):
    j=json.loads(l)
    if j['g'].startswith(g) and j['t']==int(t): print(j['map']); break
P
)
bin/fed/$B --list /dev/null --ticks /dev/null --positions $MAP=runs/prove.jsonl --max $([ $R = 0 ] && echo $((D-1)) || echo $R) --maxdist 99 --bound 1 --ties 1 --budget 24 --growth 10 --threads ${THREADS:-4} --entries 1000000 --one-bits 22 --near-bits 22 --pairs 0 --out runs/proved.jsonl > runs/proved.err 2>&1
python3 prove.py
