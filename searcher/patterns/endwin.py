# endwin.py NAME..: hp left of the winner, by who won, and hp both sides had when the game (from tick 0 of the file) began: do we win by much and lose by little?
import json,sys,glob,os,collections,numpy as np
for n in sys.argv[1:]:
    R=collections.defaultdict(dict)
    for l in open(f'end/{n}/hits.out'):
        if l[0]!='{': continue
        j=json.loads(l)
        if 'k' in j: R[j['g']][j['tick']]=j
    W=[];Ls=[];D=0;S=[]
    for p in glob.glob(f'end/{n}/rep/*'):
        g=os.path.basename(p)[:-6]; r=R.get(g)
        if not r: continue
        L=open(p).read().strip().split('\n'); a=[b['name'] for b in json.loads(L[0])['bots']].index('A'); e=json.loads(L[-1]); w=e.get('winner'); k=r[max(r)]
        u,v=k['side'][a]['hp'],k['side'][1-a]['hp']
        if w==a+1: W.append(u)
        elif w in (1,2): Ls.append(v)
        else: D+=1
    print(n,'won',len(W),'lost',len(Ls),'drawn',D,'| last hp seen of the winner: we %.1f (median %.0f), they %.1f (median %.0f)'%(np.mean(W),np.median(W),np.mean(Ls),np.median(Ls)))
    print('   ours:',sorted(int(x) for x in W)); print('   theirs:',sorted(int(x) for x in Ls))
