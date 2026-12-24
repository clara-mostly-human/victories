#!/bin/zsh
# prod.sh BIN MAP FILE TICKS PER OUT FIRST LAST: FILE in pieces of PER positions, answers (only TICKS to go) to OUT.NN.jsonl; those left open with "open"
unsetopt bgnice; cd /Users/me/Projects/victris/race; B=$1 M=$2 F=$3 D=$4 P=$5 O=$6
for k in $(seq $7 $8); do
  n=$(printf %02d $k); [ -s $O.$n.jsonl ] && continue
  sed -n "$((k*P+1)),$(((k+1)*P))p" $F > runs/prod_in.jsonl; [ -s runs/prod_in.jsonl ] || break
  MAP=$M ./alike.sh $B $D runs/prod_in.jsonl prod > runs/al_prod.txt 2>&1
  python3 -I - $D runs/al_prod.jsonl $O.$n.jsonl runs/prod_in.jsonl <<'P'
import json,sys
D=int(sys.argv[1]); near=0.01*(1+0.8*(D-2))+2e-4; n=o=0; A={}
for l in open(sys.argv[2]):
    j=json.loads(l)
    if j['d']==D: A[j['g']]=j
N=[json.loads(l)['game'] for l in open(sys.argv[4])]
with open(sys.argv[3]+'.part','w') as f:
    for g in N:
        j=A.get(g)
        if j is None: print('MISSING',g); continue
        r={'game':g,'d':D,'lo':round(j['lo'],4),'hi':round(j['hi'],4)}; n+=1
        if j['hi']-j['lo']>2*near: r['open']=True; o+=1
        f.write(json.dumps(r)+'\n')
import os; os.rename(sys.argv[3]+'.part',sys.argv[3]); print(sys.argv[3],n,'answers,',o,'open')
P
  echo "$(date '+%H:%M:%S') piece $n: $(grep real runs/al_prod.err | awk '{print $1}') s"; mv runs/al_prod.err runs/al_prod_$M.$n.err
done
