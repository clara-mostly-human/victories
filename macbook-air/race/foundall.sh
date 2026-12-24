#!/bin/zsh
# foundall.sh BIN TICKS N TAG: every position of the fixed set solved in whole waves by itself, and up to N of the positions met (any ticks to go) solved
# again by the CPU. Sum in runs/fa_TAG.txt
unsetopt bgnice; cd /Users/me/Projects/victris/race; O=runs/fa_$4.txt; : > $O
for l in "${(@f)$(python3 -c "
import json
for l in open('fixed/fixed60.jsonl'):
    j=json.loads(l); print(j['g'].split('_')[0]+'_'+str(j['t']),j['map'],j['t'])")}"; do
  k=(${=l}); rm -f runs/prove.jsonl
  WAVE_FOUND=$PWD/runs/prove.jsonl:0:$3:$k[3] ./pick.sh $1 $2 $k[1] > /dev/null 2>&1
  echo "$k[1] $(./found.sh $1 $k[2] $(($2-1)) 2>&1 | cut -c1-600 | tr '\n' ' ' | cut -c1-1500)" >> $O
done
python3 - $4 <<'P' >> $O
import re,sys
n=no=b=0
for l in open('runs/fa_%s.txt'%sys.argv[1]):
    m=re.search(r'(\d+) positions, (\d+) without an answer, (\d+) wrong',l)
    if m: n+=int(m[1]); no+=int(m[2]); b+=int(m[3])
print('ALL',n,'positions,',no,'without an answer,',b,'wrong')
P
