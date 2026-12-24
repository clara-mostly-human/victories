# python3 -I follow.py BOOK FILE-WITH-%s...: lines a turn of each playbook against v11's on the same turns, hidden and in sight
import json,sys,glob,re,statistics as st
runs=sorted({re.sub(r'-v11\.jsonl$','',f) for f in glob.glob('/Users/me/Projects/victris/split/join/games/fo/*-v11.jsonl')})
read=lambda f:{q['tick']:(q['since'],q['books'][0]) for q in map(json.loads,(l for l in open(f) if l.endswith('}\n')))}
for r in runs:
    a=read(r+'-v11.jsonl')
    for f in sorted(glob.glob(r+'-*.jsonl')):
        b=read(f); 
        for near in (True,False):
            k=[t for t in a if t in b and (a[t][0]==0)==near and 'flow' in a[t][1]['note'] and 'flow' in b[t][1]['note']]
            if k: 
                x,y=[a[t][1]['lines'] for t in k],[b[t][1]['lines'] for t in k]
                print(r.split('/')[-1],f.split('-')[-1][:-6].ljust(10),'in sight' if near else 'hidden  ',len(k),f'v11 {st.mean(x):,.0f}, this {st.mean(y):,.0f} ({st.mean(y)/st.mean(x)-1:+.1%}); other turn on {sum(a[t][1]["turn"]!=b[t][1]["turn"] for t in k)}')
