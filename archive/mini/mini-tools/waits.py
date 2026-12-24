# time from our answer to the next observation, per game, from the bots' own recordings
import gzip,json,glob,statistics as st
D='/Volumes/Projects/victris/'
for bot in ('quarter-master','foot-soldier','spy-master','shock-trooper'):
    M={}
    for l in open(D+f'logs/{bot}/{bot}-2026-12-22.jsonl'):
        if '"t":"match"' in l:
            d=json.loads(l); M[d['match']]=d
    for fam in ('songbird','others'):
        w=[];th=[];cy=[];g=0;pond=[]
        for m,d in M.items():
            if d['ts']<1797959700000 or (d['opponent'] in('songbirdx_com','sonbirdx_com_easy'))!=(fam=='songbird'): continue
            try: F=[json.loads(l) for l in gzip.open(D+f'data/fights/2026-12-22/{m}-{bot}.jsonl.gz','rt')]
            except Exception: continue
            g+=1; pond.append(d.get('pondered')); out=None;inn=None
            for x in F:
                if x['t']=='in' and x['msg'].get('type')=='observation':
                    if out and inn: w.append(x['ts']-out); cy.append(x['ts']-inn)
                    inn=x['ts'];out=None
                elif x['t']=='out' and x['msg'].get('tick') is not None and inn: out=x['ts']; th.append(out-inn)
        if len(w)>50:
            q=st.quantiles(w,n=20); qc=st.quantiles(cy,n=20); print(bot,fam,'games',g,'turns',len(w),'wait ms: 5%',round(q[0]),'25%',round(q[4]),'median',round(st.median(w)),'75%',round(q[14]),'95%',round(q[18]),'mean',round(st.mean(w)),'| our answer median',round(st.median(th)),'| whole turn median',round(st.median(cy)),'| pondered',pond[:3])
