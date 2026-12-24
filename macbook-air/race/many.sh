#!/bin/zsh
# many.sh BIN TFILE N: the same solve N times; how often g5112578 32 comes out wrong (true: -3.528), and inner positions checked by the CPU
cd /Users/me/Projects/victris/race; rm -f $TMPDIR/m.txt
for i in $(seq $3); do WAVE_FOUND=$PWD/runs/prove.jsonl:0:100000:32 ./bis.sh $1 $2 m | tail -1 >> $TMPDIR/m.txt; [ -n "$PROVE" ] && ./found.sh $1 columns-21 2 | grep positions, ; done
python3 - <<'P'
import json,os
v=[json.loads(l) for l in open(os.environ['TMPDIR']+'/m.txt')]
bad=[j for j in v if j['lo']>-3.528+.003 or j['hi']<-3.528-.003]
print(len(v),'runs,',len(bad),'wrong;',[(round(j['lo'],3),round(j['hi'],3)) for j in v])
P
