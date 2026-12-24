# versions.py: the table of live versions: commit, networks, mean new lines a move per map (from the bots' own logs, ticks with a search), and the change against the version before
import json,os,sys
V='/Volumes/Projects/victris/'; OUT='/Volumes/Projects/infra/ha/out/live-versions.md'
# bot, version, commit, release, networks, the version it is measured against
T=[('quarter-master','v13','9a7ccb570','r86','c220-p140-mix (Neural Engine)',None),('quarter-master','v15','3b25137ab','r90','c220-p200-a90 (Neural Engine)',None),
('shock-trooper','v22','7b186c03a','r85','c220-p200','v21'),('shock-trooper','v23','a137763','r88','c220-p200-a70','v22'),
('spy-master','v17','7b186c03a','r85','c220-p140-mix','v16'),('spy-master','v18','48068d8','r87','c220-p200','v17'),('spy-master','v19','48068d8','r87','c220-p200-a80','v18'),
('field-marshal','v10','560bb83','r60','small ones, processor',None)]
AIR=[('foot-soldier','v34','257864970 (Air), 5d9843193 (mini)','r89','air-bot wide','sight 557,885 / hidden 649,552 and 751,575 / 759,131 (two pillars games, from the Air\'s log)'),
('foot-soldier','v35','6945e4ea7 (Air), 5d9843193 (mini)','r89','as v34','sight 836k (567 moves) | sight 959k, hidden 1,306k (285) | sight 820k, hidden 1,119k (244)'),
('foot-soldier','v36','as v35, open map with the unseen turns, since 5:49 PM on Dec 23','r89','as v34','from the Air\'s log'),
('foot-soldier','v37','5796bb4ba (Air) since 8:38 PM on Dec 23, 5d9843193 (mini)','r89','c220-p200-a90','sight and hidden together 702k | level with v36 | level with v36 (the Air\'s own test)')]
MAPS=('arena-21','columns-21','pillars-21'); want={(b,x) for b,v,_,_,_,p in T for x in (v,p) if x}
R={}
for b in {t[0] for t in T}:
    for day in ('2026-12-22','2026-12-23','2026-12-24','2026-12-25'):
        f=f'{V}logs/{b}/{b}-{day}.jsonl'
        if not os.path.exists(f): continue
        k=None
        for l in open(f):
            if '"t":"hello"' in l: d=json.loads(l); k=(b,d.get('version'),d.get('map')); G=d.get('match')
            elif k and k[:2] in want and '"t":"tick"' in l:
                d=json.loads(l); n=d.get('fresh') or 0
                if d['why'].startswith('pv') and n>0: r=R.setdefault(k,[0,0,set()]); r[0]+=n; r[1]+=1; r[2].add(G)
def cell(b,v,m,p):
    r=R.get((b,v,m))
    if not r: return '–'
    s=f'{r[0]/r[1]/1000:.0f}k ({len(r[2])} games)'; q=R.get((b,p,m)) if p else None
    if q: c=(r[0]/r[1])/(q[0]/q[1])-1; s+=f', {c:+.0%}'+(' **over 10% less**' if c<-.1 else '')
    return s
L=['# Live versions: commit, networks, new lines a move','','Mean new lines a move, with the change against the version before. A drop of more than 10% on a map stops a release.','','| Bot | Version | Commit | Release | Networks | Open map | Columns | Pillars |','|---|---|---|---|---|---|---|---|']
for b,v,c,r,n,p in T: L.append(f'| {b} | {v} | {c} | {r} | {n} | '+' | '.join(cell(b,v,m,p) for m in MAPS)+' |')
for b,v,c,r,n,s in AIR: L.append(f'| {b} | {v} | {c} | {r} | {n} | {s} |'+('' if ' | ' in s else ' | |'))
open(OUT,'w').write('\n'.join(L)+'\n'); print('\n'.join(L))
