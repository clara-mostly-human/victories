import json,collections,statistics as st
G=json.load(open('/private/tmp/claude-501/s/780094771699/scratchpad/clock/ticks.json'))
q=lambda v,p: sorted(v)[min(len(v)-1,int(p*len(v)))]
O=[];C=[];J=collections.Counter()
for g in G:
    for t,c,a in g['T']:
        if a is None: J['no answer']+=1; continue
        if a>=200: O.append(c-a); C.append(c)
        else: J['short']+=1
print(len(G),'games',len(O),'searched ticks',dict(J)); print('charge minus our time: median',q(O,.5),'mean',round(st.mean(O),1),{p:q(O,p) for p in(.9,.99,.999,.9999)},'max',max(O))
for x in(100,200,250,300,350,400,450,500,550): print('over',x,sum(o>x for o in O),end=' | ')
print(); print('charged 1000+:',sum(c>=1000 for c in C),'lost turns in games',sum(g['lost'] or 0 for g in G))
for m in('arena-21','columns-21','pillars-21'):
    N=[len(g['T'])+1 for g in G if g['map']==m]; S=[len(g['T'])+1 for g in G if g['map']==m and 'songbirdx_com'==g['opp']]
    print(m,len(N),'median',q(N,.5),'p90',q(N,.9),'max',max(N),'over 450:',round(100*sum(n>450 for n in N)/len(N)),'% | songbirdx_com',len(S),q(S,.5),q(S,.9),max(S),' clock left at the end median',q([g['left'] for g in G if g['map']==m],.5),'least',min(g['left'] for g in G if g['map']==m))
