import json,sys
n=0
def f(d,i):
    x=d['f%d'%i]; return '%s hp%d st%d/%d cd m%d d%d a%s pw%d'%(x['pos'],x['hp'],x['state'],x['state_left'],x['cd_move'],x['cd_dash'],x['cd_attack'],x['power'])
for l in open(sys.argv[1], errors='ignore'):
    l=l.replace('\x00','')
    if not l.startswith('{'): print(l.strip()[:200]); continue
    j=json.loads(l); n+=1
    if n>int(sys.argv[2]): continue
    a,b=j['pair']
    print(j['g'],'depth',j['depth'],'worth',[round(w,2) for w in j['worth']])
    for d in (a,b):
        print('   t',d['tick'],'zone',d['zone'],'seat',d['seat'],'| f0',f(d,0),'| f1',f(d,1),'| shots',d['n_shots'],[(s['owner'],s['pos'],s['target'],s['traveled'],s['bounces']) for s in d['shots']],'areas',[(s['owner'],s['pos'],s['in']) for s in d['areas']])
print(n)
