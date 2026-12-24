#!/bin/zsh
# cmp.sh MAP LINES WIDTH CAP: visits at the root that differ, by position
cd /Users/me/Projects/victris/split; W=nets/w128x64.s1.json; T=/private/tmp/claude-502/s/540789133633/scratchpad/wc-$1-$2-$3-$4; ./bin-waveref $1 $W $2 $3 $4 > $T.r & ./bin-wavemine $1 $W $2 $3 $4 > $T.m & wait
python3 - $T $@ <<'P'
import sys
o=[]
for a,b in zip(open(sys.argv[1]+'.r'),open(sys.argv[1]+'.m')):
    v=lambda t:[list(map(int,x.split(','))) for x in t.split()[-2:]]
    o.append(sum(abs(x-y) for p,q in zip(v(a),v(b)) for x,y in zip(p,q))//2)
print(*sys.argv[2:],'visits that differ:',*o)
P
