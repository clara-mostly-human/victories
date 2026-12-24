import re,sys
t=open(sys.argv[1],errors='replace').read().split('table\n')[-1].split('\n')
V={0:{},1:{}}
for l in t:
    m=re.match(r'side (\d) (\S+) mix (\S+) fresh (\d):(.*)',l)
    if not m:
        if l.startswith('made'): continue
        break
    z=int(m[1])
    for a,b in re.findall(r' (\S+?)=(\S+)',m[5]):
        V[z][(m[2],a) if z==0 else (a,m[2])]=b
n=0
for k in V[0]:
    if k in V[1]:
        a,b=V[0][k],V[1][k]
        if a!=b:
            f=lambda s:[float(x) for x in s.split('[')[-1].strip(']').split(',')] if s!='?' else None
            x,y=f(a),f(b)
            if x and y and max(abs(x[min(i,len(x)-1)]-y[min(i,len(y)-1)]) for i in range(4))<0.05: continue
            n+=1; print(k,a,b)
print(n,'of',len(set(V[0])&set(V[1])))
