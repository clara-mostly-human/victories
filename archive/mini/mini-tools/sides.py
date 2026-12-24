# sides.py [FROM_MS]: quarter-master (Neural Engine) beside the two GPU scouts, against the same opponents since it began: games, wins, hp dealt and taken a game (the program's own count)
import sqlite3,json,sys
T=int(sys.argv[1]) if len(sys.argv)>1 else 1798053930000
c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True)
R={}; V={}
for b,v,o,m,r,d,h in c.execute("select bot,version,opponent,map,result,detail,opponent_rating from matches where bot in('quarter-master','spy-master','shock-trooper') and started_ms>=? and result is not null and voided=0",(T,)):
    if b=='quarter-master' and v=='v12': continue
    x=json.loads(d).get('damage',{}) if d else {}
    de=sum(n for k,n in x.items() if k.startswith('dealt')); ta=sum(n for k,n in x.items() if k.startswith('taken')); V.setdefault(b,set()).add(v)
    k=o if 'bird' in o else o.split('-')[0]+'-*' if o.split('-')[0] in('cozy','im','mort','safster','lem') else o
    for key in((k,b),('ALL',b),('songbirds' if 'bird' in o else 'others',b),('map '+m[:-3]+(' songbirds' if 'bird' in o else ' others'),b)): R.setdefault(key,[]).append((r=='win',de,ta,h or 0))
B=('quarter-master','spy-master','shock-trooper'); print({b:sorted(V.get(b,())) for b in B})
f=lambda x: f"{len(x):3} g {sum(a[0] for a in x):3} w {sum(a[1] for a in x)/len(x):4.0f}/{sum(a[2] for a in x)/len(x):4.0f}" if x else ' '*19
Q={k for k,b in R if b=='quarter-master'}
print(f"{'opponent':26}"+''.join(f'{b:23}' for b in B)+' (games, wins, dealt/taken a game)')
for k in sorted({k for k,b in R},key=lambda k:(k!='ALL',k not in('songbirds','others'),not k.startswith('map'),k)): print(f'{k:26}'+''.join(f'{f(R.get((k,b),[])):23}' for b in B)+('' if k in Q else ' not met by quarter-master'))
# the same opponents and maps only: every scout weighted to quarter-master's mix
P={}
for b,o,m,r,d in c.execute("select bot,opponent,map,result,detail from matches where bot in('quarter-master','spy-master','shock-trooper') and started_ms>=? and result is not null and voided=0 and not (bot='quarter-master' and version='v12')",(T,)):
    x=json.loads(d).get('damage',{}) if d else {}; g='songbirdx_com' if o=='songbirdx_com' else 'easy' if 'bird' in o else 'others'
    P.setdefault((g,m,b),[]).append((r=='win',sum(n for k,n in x.items() if k.startswith('dealt'))-sum(n for k,n in x.items() if k.startswith('taken'))))
for b in B[1:]:
    n=w=h=q=qh=0
    for (g,m,z),x in P.items():
        if z!='quarter-master' or (g,m,b) not in P: continue
        y=P[g,m,b]; n+=len(x); q+=sum(a[0] for a in x); qh+=sum(a[1] for a in x); w+=len(x)*sum(a[0] for a in y)/len(y); h+=len(x)*sum(a[1] for a in y)/len(y)
    if n: print(f"same mix of opponents and maps ({n} games): quarter-master {q/n:.0%} won, {qh/n:+.0f} hp a game; {b} {w/n:.0%}, {h/n:+.0f} hp")
