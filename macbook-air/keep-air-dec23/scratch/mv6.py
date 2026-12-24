# what the table lacks between steps, by which weapons are on: distance bands times each weapon's wait
import sys,json,collections,math
sys.argv=['x']+sys.argv[1:]
src=open('/private/tmp/claude-502/s/621602841417/scratchpad/mv4.py').read().split("for nme,sel in (")[0]
exec(src)
BANDS=[(1,2),(3,4),(5,6)]
def feats(t,g,row):
    d=(0,0) if g=='stand' else D[g.split()[1]]
    a=t['us']['at']; b=t['them']['at']; p=(a[0]+d[0],a[1]+d[1]); st=t['state']; tk=st['tick']
    val={(x,y,bool(c)):v for x,y,c,v in row}
    if (*d,False) not in val: return None
    me=st['fighters'][t['seat']]['id']; e=[x for x in st['areas'] if x['owner']!=me]
    f={'table':val[(*d,False)],'stand':float(g=='stand'),'their frost, bursts in 1-2':float(any(ch(p,x['pos'])<=1 and x['explodes_tick']-tk<=2 for x in e))}
    dd=ch(p,b); cu=st['fighters'][t['seat']]['cooldowns']; ct=st['fighters'][1-t['seat']]['cooldowns']
    for lo,hi in BANDS:
        on=float(lo<=dd<=hi); q=f'at {lo}-{hi}'
        f[q]=on
        for w,c in (('repulsor',5),('ranged',2),('frostburst',5)):
            f[f'{q}, their {w} cold']=on*(ct[w]>c); f[f'{q}, our {w} cold']=on*(cu[w]>c)
    f['sees them']=float(los(p,b))
    return f
for nme,sel in (('our dash ready',lambda t:t['us']['dash']==0),('our dash gone',lambda t:t['us']['dash']>0)):
    for k in (2,): print(nme,(12,24)[k-2],'ticks'); go(sel,k)
