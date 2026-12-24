# the 97 turns: bundle with (ended) and without (plain) the cure, empty and carried tree; off = said minus the table of all pairs solved by the same program
import json,os,statistics as st
def rd(f): return {(d['game'],d['tick']):d for d in map(json.loads,open(f))} if os.path.exists(f) else {}
P={'v36':rd('turns/today.jsonl'),'plain':rd('turns/b/plain.jsonl'),**{t:rd(f'turns/b/{t}.jsonl') for t in ('t64','t256','t1024')},'first16':rd('turns/b/first/ended.jsonl')}
P={p:x for p,x in P.items() if len(x)>90}
ks=[k for k in P['v36'] if all(k in x and min(x[k]['table'])>1 for x in P.values())]
print(len(ks),'turns with a choice for both, done by all')
def line(name,o,extra=''):
    a=[abs(x) for x in o]; print(f"{name:26} off mean {sum(a)/len(a):.4f}  median {st.median(a):.4f}  signed {sum(o)/len(o):+.4f}  >.03: {sum(x>.03 for x in a)}  >.1: {sum(x>.1 for x in a)}  most {max(o,key=abs):+.3f} {extra}")
for p in P:
    line(p,[P[p][k]['said']-P[p][k]['solved'] for k in ks],'lines %d'%st.mean(P[p][k]['lines'] for k in ks))
    for k in P[p]:
        if k[0].startswith('g6381491') and k[1]==262: print('     tick 262: says %+.3f, solved %+.3f'%(P[p][k]['said'],P[p][k]['solved']))
print('same first turn as plain:',{p:sum(P['plain'][k]['first']==P[p][k]['first'] for k in ks) for p in P})
p2=rd('turns/b/plain2.jsonl'); kk=[k for k in ks if k in p2]; print('plain against its own second pass:',sum(P['plain'][k]['first']==p2[k]['first'] for k in kk),'of',len(kk),'; value moved',round(st.mean(abs(P['plain'][k]['said']-p2[k]['said']) for k in kk),4))
