import json,glob,sys
Q='/private/tmp/claude-501/s/780094771699/scratchpad/qm13/'
def load(d,side):
    G={}
    for f in sorted(glob.glob(Q+d+f'/duel-{side}-*.jsonl')):
        for l in open(f):
            r=json.loads(l)
            if r.get('t')=='tick': G.setdefault(r['match'],{})[r['tick']]=r
    return G
a,b=sys.argv[1:3]
for side in('a','b'):
    X,Y=load(a,side),load(b,side)
    for m in X:
        if m not in Y: continue
        first=None
        for t in sorted(X[m]):
            if t not in Y[m]: first=(t,'end'); break
            p,q=X[m][t],Y[m][t]
            if p['turn']!=q['turn']: first=(t,p['why'],p['turn'],q['turn'],[(r.get('fresh'),r.get('reused'),round(r['us']/1000),r['enemy_seen'],r.get('score')) for r in(p,q)]); break
        lines=next(((t,X[m][t].get('fresh'),Y[m][t].get('fresh'),X[m][t].get('reused'),Y[m][t].get('reused'),X[m][t]['why']) for t in sorted(X[m]) if t in Y[m] and (X[m][t].get('fresh'),X[m][t].get('reused'),X[m][t].get('score'))!=(Y[m][t].get('fresh'),Y[m][t].get('reused'),Y[m][t].get('score'))),None)
        print(side,m,'ticks',len(X[m]),len(Y[m]),'first other turn',first,'| first other count/score',lines)
