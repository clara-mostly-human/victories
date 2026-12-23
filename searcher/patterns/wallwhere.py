# wallwhere.py NAME..: the pushes into walls we take and give, a game: near a health pad (3 tiles), near a power pad, elsewhere; what we did in the turn (mode, hidden) and whether our dash was ready
import json,sys,glob,os,collections
def ch(a,b): return max(abs(a[0]-b[0]),abs(a[1]-b[1]))
for n in sys.argv[1:]:
    R=collections.defaultdict(dict);H=collections.defaultdict(list)
    for l in open(f'end/{n}/hits.out'):
        if l[0]!='{': continue
        j=json.loads(l)
        if 'k' in j: R[j['g']][j['tick']]=j
        else: H[j['g']].append(j)
    C=collections.Counter();G=0
    for p in glob.glob(f'end/{n}/rep/*'):
        g=os.path.basename(p)[:-6]; r=R.get(g)
        if not r: continue
        h=json.loads(open(p).readline()); a=[b['name'] for b in h['bots']].index('A'); G+=1; rec={}
        for l in open(f"end/{n}/rec/columns-21-{h['seed']}-{a}.jsonl"): j=json.loads(l); rec[j['tick']]='hidden' if j.get('hidden') else j['mode'][:3]
        for x in H[g]:
            if x['by']!='wall' or x['tick'] not in r: continue
            w='we' if x['v']==a else 'they'; at=r[x['tick']]['side'][x['v']]['pos']; s=r[x['tick']]['side'][x['v']]
            C[w,'at']+=1; C[w,'place','health' if min(ch(at,(10,2)),ch(at,(10,18)))<=3 else 'power' if min(ch(at,(10,8)),ch(at,(10,12)))<=2 else 'else']+=1
            C[w,'dash '+('ready' if s['wait'][1]==0 else 'gone')]+=1; C[w,'mode',rec.get(x['tick'],'none')]+=1; C[w,'tick','%d00'%(x['tick']//100)]+=1; C[w,'did','stand' if s['go']==0 else 'step' if s['go']<9 else 'dash']+=1
    print(n,G,'games'); 
    for w in('we','they'): print('  ',w,{' '.join(k[1:]):round(v/G,2) for k,v in sorted(C.items(),key=lambda z:str(z)) if k[0]==w})
