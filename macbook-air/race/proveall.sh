#!/bin/zsh
# proveall.sh BIN TICKS R N TAG: every position of the fixed set solved in waves, and up to N of the positions met on the way (R ticks to go, 0: any)
# solved again by the CPU. Sum in runs/pa_TAG.txt
unsetopt bgnice; cd /Users/me/Projects/victris/race
: > runs/pa_$5.txt
for k in $(python3 -c "
import json
for l in open('fixed/fixed60.jsonl'):
    j=json.loads(l); print('%s_%d'%(j['g'].split('_')[0],j['t']))"); do
  echo "$k $(MOST=${MOST:-300} ./prove.sh $1 $2 $k $3 $4 2>&1 | grep 'positions,\|WRONG\|floor\|ceiling' | cut -c1-260 | tr '\n' ' ' | cut -c1-700)" >> runs/pa_$5.txt
done
python3 - $5 <<'P' >> runs/pa_$5.txt
import re,sys
n=no=b=0
for l in open('runs/pa_%s.txt'%sys.argv[1]):
    m=re.search(r'(\d+) positions, (\d+) without an answer, (\d+) wrong',l)
    if m: n+=int(m[1]); no+=int(m[2]); b+=int(m[3])
print('ALL',n,'positions,',no,'without an answer,',b,'wrong')
P
