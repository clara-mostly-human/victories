# share.py SOURCE-GLOB WEIGHED-GLOB HP ALONE: the rule's changes by the share of the search's lines the replacement had
import json,glob,sys,math
src,wg,hp,al=sys.argv[1],sys.argv[2],float(sys.argv[3]),float(sys.argv[4])
H={}
for f in glob.glob(src):
    for l in open(f):
        try: v=json.loads(l)
        except: continue
        if 'searched' in v: H[(v['game'],v['tick'])]=v
def ms(l):
    if not l: return '-'
    m=sum(l)/len(l); return f'{m:+.1f} ± {1.96*math.sqrt(sum((v-m)**2 for v in l)/max(1,len(l)-1)/len(l)):.1f}, sum {sum(l):+.0f}; better {sum(v>.4 for v in l)} worse {sum(v<-.4 for v in l)}'
rows=[];n=miss=0
for f in sorted(glob.glob(wg)):
    for l in open(f):
        try: r=json.loads(l)
        except: continue
        n+=1; w=[w for w in r['ways'] if w['hp']==hp and w['alone']==al and w['tiles']==3 and w['cores']==1]
        if not w or not w[0]['changed']: continue
        w=w[0]; v=H.get((r['game'],r['tick']))
        if not v: miss+=1; continue
        x=v['x']; q=v['searched']; W=[p[1] for p in v['places']]; s=sum(W[:len(q)]); b=json.dumps(w['now'],sort_keys=True)
        sh=sum(W[i]/s*a[1]/max(1,sum(c[1] for c in q[i][1][x])) for i in range(len(q)) for a in q[i][1][x] if json.dumps(a[0],sort_keys=True)==b)
        rows.append((sh,[p-z for p,z in zip(r['gives'],w['gives'])],r['since']))
print(n,'turns,',len(rows),'changes, without a source',miss)
for a,b in ((0,.02),(.02,.1),(.1,.25),(.25,1.01),(0,.1),(.1,1.01)):
    q=[r for r in rows if a<=r[0]<b]; print(f'  share {a:4} to {b:4}: {len(q):3} | 4 ticks {ms([r[1][3] for r in q if len(r[1])>3])} | 5 ticks {ms([r[1][4] for r in q if len(r[1])>4])} | 6 ticks {len([1 for r in q if len(r[1])>5])}: {ms([r[1][5] for r in q if len(r[1])>5])}')
