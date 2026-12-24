# open.py D: which of share.ticks are open in runs/b64.txt, beside the CPU's worth and plays
import json,sys
D=int(sys.argv[1]); R='/Users/me/Projects/victris/race/'
t=open(R+'runs/b64.txt').read().split('\n'); print(t[0]); v=eval(t[1].strip()); L=[l.split() for l in open(R+'share.ticks')]
W={}
for l in open(R+'runs/cpu64.jsonl'):
    j=json.loads(l); r=[x for x in j['rows'] if x['d']==D]
    if r and r[0].get('steps') and not r[0].get('stopped'): W[(j['g'],j['t'])]=(r[0].get('worth'),r[0]['steps'])
for i,(a,b) in enumerate(v):
    k=(L[i][0],int(L[i][1])); w=W.get(k); bad=w and w[0] is not None and not(a-0.02<=w[0]<=b+0.02)
    if b-a>0.008*(1+0.8*(D-2))+0.0001 or bad: print(i+1,L[i][:2],a,b,'cpu',w,'WRONG' if bad else '')
