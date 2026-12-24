import json,collections,csv,sys
S='/private/tmp/claude-501/s/780094771699/scratchpad/'; CLEAN=1797959580000
K={r[0]:r for r in json.load(open(S+'zonegames.json'))}; B=('songbirdx_com','sonbirdx_com_easy')
def net(b,v):
    if b=='shock-trooper': return {'v13':'live big','v14':'blind gen 60','v15':'blind gen 80','v16':'blind gen 100'}.get(v,'older')
    if b=='spy-master': return 'live big' if v in('v11','v12') else 'older'
    if b=='foot-soldier' and v=='v30': return 'small, blind-taught'
    return 'live small'
rows=[]
for l in open(S+'zonecount.jsonl'):
    x=json.loads(l); m=x['file'].split('/')[-1][:-6]; r=K[m]; i=x['bots'].index(r[1]); u,t=x['s'][i],x['s'][1-i]
    if r[8] not in('last_standing','all_dead'): continue
    rows.append(dict(match=m,clean=r[6]>=CLEAN,bot=r[1],version=r[2],network=net(r[1],r[2]),opponent=r[3],opponent_version=r[4],songbird=r[3] in B,result=r[5],ticks=x['ticks'],
      **{'our_'+k:v for k,v in u.items()},**{'their_'+k:v for k,v in t.items()}))
if __name__=='__main__':
    C=[r for r in rows if r['clean']]
    def avg(g,k): return sum(r[k] for r in g)/len(g)
    def show(name,g):
        if not g: return
        L=[r for r in g if r['result']=='loss']; W=[r for r in g if r['result']=='win']
        lz=[r for r in L if r['our_zone']>0]; a=[r for r in L if r['our_zone']>r['their_hp']]; b=[r for r in L if r['our_zone']>r['their_hp']+r['their_zone']]; d=[r for r in L if r['their_taken']>r['our_taken']]
        print(f"{name:34} n {len(g):3} W {len(W):3} L {len(L):3} | zone {avg(g,'our_zone'):5.1f}/{avg(g,'their_zone'):5.1f} hpads {avg(g,'our_hpads'):.2f}/{avg(g,'their_hpads'):.2f} healed {avg(g,'our_healed'):5.1f}/{avg(g,'their_healed'):5.1f} power {avg(g,'our_power'):.2f}/{avg(g,'their_power'):.2f} dealt {avg(g,'their_taken'):6.1f} taken {avg(g,'our_taken'):6.1f} ticks {avg(g,'ticks'):.0f} | losses w zone {len(lz)}, ours>their hp {len(a)}, both back {len(b)}, dealt more {len(d)}")
    for sb in (True,False):
        print('== songbirds' if sb else '== others')
        g=[r for r in C if r['songbird']==sb]; show('all',g)
        for n in ('live big','live small','blind gen 60','blind gen 80','blind gen 100','small, blind-taught'): show(n,[r for r in g if r['network']==n])
        for res in ('win','loss'): show('  only '+res,[r for r in g if r['result']==res])
    print('== easy vs real'); 
    for o in B: show(o,[r for r in C if r['opponent']==o])
    print('== all since Dec 22 0:00Z'); 
    for sb in (True,False): show('songbirds' if sb else 'others',[r for r in rows if r['songbird']==sb])
    print('== losses, clean, our zone>0')
    for r in sorted((r for r in C if r['result']=='loss' and r['our_zone']),key=lambda r:-r['our_zone']): print(r['match'],r['bot'],r['version'],r['opponent'],'zone',r['our_zone'],'in',r['our_zone_ticks'],'ticks, stood still',r['our_zone_still'],'| theirs',r['their_zone'],'their hp',r['their_hp'],'dealt',r['their_taken'],'taken',r['our_taken'],'healed',r['our_healed'],r['their_healed'],'first',r['our_first_zone'],'end',r['ticks'])
