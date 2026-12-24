#!/bin/zsh
# pick.sh BIN TICKS GAME_TICK [args]: one position of the fixed set by the start of its game's name and tick, eg g6052799_117
unsetopt bgnice; cd /Users/me/Projects/victris/race; B=$1; D=$2; K=$3; shift 3
export SET=$(python3 - $K <<'P'
import json,sys
g,t=sys.argv[1].rsplit('_',1); d='fixed/'
for l in open(d+'fixed60.jsonl'):
    j=json.loads(l)
    if j['g'].startswith(g) and j['t']==int(t):
        f='fixed/pick_%s.jsonl'%sys.argv[1]; open(f,'w').write(json.dumps({'state':j['state'],'us':j['x'],'game':j['g']})+'\n'); print('%s=%s'%(j['map'],f)); break
P
)
./one.sh $B $D pk_$K $@ | tail -1; python3 one.py pk_$K v | grep "^close\|^far\|^hard\|WRONG"
