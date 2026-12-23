# hidhit.py [--from F] DIR..: hits taken while the two don't see each other (at the tick before): how long since they last did, whether the shot was fired in sight, what the one hit did, a game; and the hidden ticks
import json,sys,glob,os,collections,numpy as np
A=sys.argv[1:]; F=0
if '--from' in A: i=A.index('--from'); F=int(A[i+1]); A=A[:i]+A[i+2:]
for d in A:
    R=collections.defaultdict(dict);H=collections.defaultdict(list)
    for l in open(d+'/hits.out'):
        if l[0]!='{': continue
        j=json.loads(l)
        if 'k' in j: R[j['g']][j['tick']]=j
        else: H[j['g']].append(j)
    G=0; C=[collections.Counter(),collections.Counter()]; T=[collections.Counter(),collections.Counter()]; S=[collections.Counter(),collections.Counter()]
    for p in glob.glob(d+'/rep/*'):
        g=os.path.basename(p)[:-6]; r=R.get(g)
        if not r: continue
        L=open(p).read().split('\n'); h=json.loads(L[0]); a=[b['name'] for b in h['bots']].index('A'); G+=1; ts=sorted(t for t in r if t>=F); last=None; hid={}
        for t in ts:
            if r[t]['side'][0]['sees']: last=t
            hid[t]=0 if last==t else (t-last if last is not None else 999)
            if hid[t]:
                for who in(0,1):
                    s=r[t]['side'][a if who==0 else 1-a]; T[who]['ticks']+=1; T[who]['stand' if s['go']==0 else 'step' if s['go']<9 else 'dash']+=1; T[who]['shot fired' if s['fires']==1 else 'frost' if s['fires']==0 else '-']+=1
        for x in H[g]:
            t=x['tick']
            if t<F or x['by']=='zone' or not hid.get(t-1,hid.get(t)): continue
            who=0 if x['v']==a else 1; ago=hid.get(t-1,hid.get(t)); s=r.get(t-1,{}).get('side'); go=s[x['v']]['go'] if s else -1
            C[who][x['by'],'just gone 1-5' if ago<6 else '6-15' if ago<16 else 'over 15']+=x['hp']; S[who][x['by'],'stood' if go==0 else 'stepped' if go<9 else 'dashed']+=x['hp']
    print(d,G,'games')
    for who,n in((0,'we '),(1,'they')):
        t=T[who]; print('  ',n,'hidden ticks a game %.0f: stand %.0f%%, dash %.1f%%; shots fired %.1f, frosts %.1f a game | lose'%(t['ticks']/G,100*t['stand']/t['ticks'],100*t['dash']/t['ticks'],t['shot fired']/G,t['frost']/G),{' '.join(k):round(v/G,1) for k,v in sorted(C[who].items())},'|',{' '.join(k):round(v/G,1) for k,v in sorted(S[who].items())})
