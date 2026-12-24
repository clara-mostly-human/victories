# python3 -I both.py SERIES:SIDE...: several series together, SIDE is the solver's (A or B)
import re,glob,sys,math,os
w=l=d=0; s=[0.0]*8; ticks=0
for a in sys.argv[1:]:
    name,side=a.split(':')
    for f in sorted(glob.glob(os.path.join(os.path.dirname(os.path.abspath(sys.argv[0])),'out',name+'-*.txt'))):
        for t in open(f):
            m=re.match(r'GAME (\S+) (\d+) (\d) (\S) ticks (\d+) dealt (\d+) (\d+) zone (\d+) (\d+) power (\d+) (\d+) health (\d+) (\d+)',t)
            if not m: continue
            w+=m[4]==side; l+=m[4] not in (side,'D'); d+=m[4]=='D'; ticks+=int(m[5])
            for i in range(4):
                x,y=int(m[6+2*i]),int(m[7+2*i])
                if side=='B': x,y=y,x
                s[2*i]+=x; s[2*i+1]+=y
n=w+l+d; p=w/max(1,w+l); z=1.96; k=max(1,w+l); mid=(p+z*z/2/k)/(1+z*z/k); h=z*math.sqrt(p*(1-p)/k+z*z/4/k/k)/(1+z*z/k)
print(f'solver form {w} won, {l} lost, {d} drawn; {p:.0%} [{mid-h:.0%}, {mid+h:.0%}]; a game, solver / v11: '+', '.join(f'{q} {s[2*i]/n:.2f} / {s[2*i+1]/n:.2f}' for i,q in enumerate(('dealt','zone','power pads','health pads'))),f'{ticks/n:.0f} ticks')
