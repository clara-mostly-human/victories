# python3 -I table.py FILE...: games won by B (the solver's side), lines a move and ticks the solver reached
import re,sys,math,collections
w=collections.Counter(); sums=collections.Counter(); by=collections.defaultdict(collections.Counter); lines=collections.defaultdict(lambda:[0,0]); deep=collections.Counter(); late=collections.Counter()
for f in sys.argv[1:]:
    for l in open(f):
        if m:=re.match(r'GAME (\S+) (\d+) (\d) (\S) ticks (\d+) dealt (\d+) (\d+) zone (\d+) (\d+) power (\d+) (\d+) health (\d+) (\d+)',l):
            w[m[4]]+=1; by[m[1]][m[4]]+=1
            for i in range(5,14): sums[i]+=int(m[i])
        elif m:=re.match(r'([AB]) (pv-gpu-flow\S*): (\d+) times, median (\S+) ms, 99% (\S+) ms, longest (\S+) ms, (\d+) lines',l):
            k=m[1]+' '+m[2]; lines[k][0]+=int(m[3]); lines[k][1]+=int(m[3])*int(m[7]); late[k]=max(late[k],float(m[6]))
        elif 'the exact solver beside them got to' in l:
            for a,b in re.findall(r'(\d+): (\d+)',l.split('{')[1].split('}')[0]): deep[int(a)]+=int(b)
n=w['A']+w['B']; print(f"with the solver {w['B']}, plain v11 {w['A']}, drawn {w['D']}", {m:f"{c['B']}-{c['A']}-{c['D']}" for m,c in by.items()})
if n:
    p=w['B']/n; z=1.96; mid=(p+z*z/2/n)/(1+z*z/n); h=z*math.sqrt(p*(1-p)/n+z*z/4/n/n)/(1+z*z/n); print(f"share {p:.0%}, 95% interval {mid-h:.0%} to {mid+h:.0%}")
g=max(1,sum(w.values())); print('  a game, with the solver / plain: '+', '.join(f'{n} {sums[i+1]/g:.1f} / {sums[i]/g:.1f}' for n,i in (('dealt',6),('zone',8),('power pads',10),('health pads',12)))+f', {sums[5]/g:.0f} ticks')
for k,(a,b) in sorted(lines.items()): print(f"  {k}: {a} moves, {b/a:,.0f} lines a move, longest {late[k]:.0f} ms")
t=sum(deep.values()); 
if t: print('  solver got to: '+', '.join(f"{d} ticks {c/t:.0%}" for d,c in sorted(deep.items()))+f" of {t} moves")
