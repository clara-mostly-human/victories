# pairs.py (M1 Max thread) FILE..: the searches of look.sh against each other on the same judged positions (mean of the differences, 1.96 standard errors; blocks of 4 positions, since neighbours are alike)
import re,sys,math
def rows(f):
    R=[]
    for l in open(f):
        if not l.startswith('LOOK'): continue
        W=re.findall(r'(\S+) (\d+) lines, off ([\d.]+) gives (-?[\d.]+) value ([\d.]+) uneven (-?[\d.]+)',l)
        R.append([(n,int(a),float(b),float(c),float(d),float(e)) for n,a,b,c,d,e in W])
    return R
def m(v,k=4):
    b=[sum(v[i:i+k])/len(v[i:i+k]) for i in range(0,len(v),k)]; x=sum(v)/len(v)
    return x,1.96*math.sqrt(sum((y-x)**2 for y in b))/len(b)
A=[r for f in sys.argv[1:] for r in rows(f)]
print(len(A),'positions')
for i,j,t in ((1,0,'new rule - today'),(2,0,'old rule - today'),(1,2,'new rule - old rule')):
    print(f'{t:20}',*(f'{n} {m([r[i][c]-r[j][c] for r in A])[0]:+.4f} +-{m([r[i][c]-r[j][c] for r in A])[1]:.4f};' for n,c in (('off',2),('gives',3),('value',4),('uneven',5))))
for i,n in enumerate(('today','new','old')):
    g=sorted((round(r[i][3],3) for r in A),reverse=True); print(n,'gives most:',g[:6],'least',g[-4:],'uneven most',sorted((r[i][5] for r in A),reverse=True)[:5])
