#!/usr/bin/env python3
import json,glob,sys,os
D=os.path.dirname(os.path.abspath(__file__))
n=stopped=0; ow=ho=sw=0; mu=mt=None; ng=0; bad=0; games=[]
for f in sorted(glob.glob(f'{D}/arena10.*.jsonl')):
    for l in open(f):
        try: d=json.loads(l)
        except Exception: continue
        if not isinstance(d,dict): continue
        n+=1
        if d['g'] not in games: games.append(d['g'])
        rows=d.get('rows',[])
        if any(isinstance(r,dict) and r.get('stopped') for r in rows) or d.get('stopped'): stopped+=1
        for r in rows:
            if not isinstance(r,dict): continue
            st=r.get('store')
            if st: ow+=st.get('other_worth',0); ho+=st.get('held_other',0); sw+=st.get('same_worth',0)
            if 'grade' in r:
                ng+=1
                for k in ('us','them'):
                    v=r.get(k)
                    if v is None: continue
                    if k=='us': mu=v if mu is None else min(mu,v)
                    else: mt=v if mt is None else min(mt,v)
                if min(r.get('us',0) or 0, r.get('them',0) or 0) < -0.05: bad+=1
print(f'positions {n} from {len(games)} games; cut short {stopped}; store same {sw} other_worth {ow} held_other {ho}; graded rows {ng}, smallest us {mu} them {mt}, under -0.05: {bad}')
