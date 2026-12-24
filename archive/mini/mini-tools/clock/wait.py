# per searched tick: our thinking time and the wait until the next tick's search ends minus its time = waiting between our answer and the next observation
import json,statistics as st,collections
D=collections.defaultdict(list)
for b in('spy-master','shock-trooper'):
    cur=None;prev=None
    for l in open(f'/Volumes/Projects/victris/logs/{b}/{b}-2026-12-23.jsonl'):
        if '"t":"hello"' in l: cur=json.loads(l); prev=None
        elif cur and '"t":"tick"' in l:
            d=json.loads(l)
            if prev and d['tick']==prev['tick']+1 and prev['us']>400000 and d['us']>300000:
                w=d['ts']-prev['ts']-d['us']/1000
                o=cur.get('opponent') or '?'
                k='songbirdx_com' if o=='songbirdx_com' else 'easy twin' if o.startswith('sonbirdx') else 'others'
                if 0<=w<1500: D[k].append((w,prev['us']/1000,cur['match'],o))
            prev=d
q=lambda v,p:sorted(v)[int(p*(len(v)-1))]
for k,v in D.items():
    w=[x[0] for x in v]; print(k,len(v),'ticks',len({x[2] for x in v}),'games; waiting ms: median',round(q(w,.5)),'p10',round(q(w,.1)),'p90',round(q(w,.9)),'mean',round(st.mean(w)))
    for add in(50,90,125,150):   # x = the part of the wait that is the opponent's: everything above the fastest usual round trip (p10 of 'others')
        base=q([x[0] for x in D['others']],.1)
        # the tick lasts max(ours, theirs)+trip: thinking add ms longer lengthens the tick only by what goes beyond the opponent's lead
        g=[max(0,add-max(0,x-base)) for x in w]; tot=[450+x for x in w]
        print(f'   {add} ms longer: the tick grows by {st.mean(g):.0f} ms, thinking and waiting together by {100*st.mean(g)/st.mean(tot):.1f}%, this move\'s own time by {100*add/450:.0f}%')
O=collections.defaultdict(list)
for x in D['others']: O[x[3]].append(x[0])
print(sorted(((round(q(v,.5)),len(v),o) for o,v in O.items() if len(v)>800),reverse=True)[:14])
