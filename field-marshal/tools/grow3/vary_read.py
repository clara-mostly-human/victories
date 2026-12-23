import json,sys,collections
rows=[]; n=0; stopped=0; part=0
for l in open(sys.argv[1]):
    j=json.loads(l); v=j['vary']
    if v.get('stopped'): stopped+=1; continue
    n+=1
    if any(r.get('stopped') for r in v['rows']): part+=1
    for r in v['rows']:
        if r.get('stopped') or r['kind']=='mirror-none': continue
        r['base']=v['worth']; r['dist']=j['dist']; r['mixn']=v['mix']; rows.append(r)
print('positions solved',n,'base not finished',stopped,'cut short',part)
def show(name,rs):
    if not rs: print(f'  {name}: none'); return
    ok=sum(1 for r in rs if r['legal'] and abs(r['loss'])<0.01)
    same=sum(1 for r in rs if abs(r['worth']-r['base'])<0.01)
    bad=[r['loss'] for r in rs if r['legal'] and abs(r['loss'])>=0.01]
    ill=sum(1 for r in rs if not r['legal'])
    print(f'  {name}: n {len(rs)} | answer still right {ok} ({100*ok/len(rs):.0f}%) | worth same {100*same/len(rs):.0f}% | cannot be played {ill} | mean hp lost when wrong {sum(bad)/len(bad) if bad else 0:.1f}')
K=lambda k:[r for r in rows if r['kind']==k]
print('MIRROR'); show('all',K('mirror'))
print('SHIFT'); S=K('shift'); show('all',S)
for lim in (2,3,4,5):
    show(f'wall, pad and zone edge all {lim}+ tiles away',[r for r in S if min(r['info']['wall'],r['info']['pad'],r['info']['zone'])>=lim])
show('pad within 2',[r for r in S if r['info']['pad']<=2]); show('wall within 2',[r for r in S if r['info']['wall']<=2]); show('zone edge within 2',[r for r in S if r['info']['zone']<=2])
print('HP'); H=K('hp'); show('all',H)
show('same number of hits left',[r for r in H if r['info']['same_hits']]); show('one or more hits fewer',[r for r in H if not r['info']['same_hits']])
show('same hits, lower hp 37+',[r for r in H if r['info']['same_hits'] and r['info']['low']>=37]); show('same hits, lower hp under 37',[r for r in H if r['info']['same_hits'] and r['info']['low']<37])
show('hits fewer, lower hp 61+',[r for r in H if not r['info']['same_hits'] and r['info']['low']>=61])
for d in ('-1','-4','-8','-12','-24','-36'): show('change '+d,[r for r in H if r['param'].split()[1]==d])
print('SHOT removed'); P=K('shot'); show('all',P)
show('flying away from its target',[r for r in P if not r['info']['toward']]); show('flying toward',[r for r in P if r['info']['toward']])
show('toward, within 4 tiles',[r for r in P if r['info']['toward'] and r['info']['dist']<=4]); show('toward, 5+ tiles',[r for r in P if r['info']['toward'] and r['info']['dist']>=5])
print('FROST removed'); A=K('area'); show('all',A); show('3+ tiles from both',[r for r in A if r['info']['dist']>=3]); show('within 2',[r for r in A if r['info']['dist']<=2])
