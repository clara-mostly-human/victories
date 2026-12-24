import re,glob
def rd(f):
    P={}
    for l in open(f):
        q=re.match(r'\s*(\d+) (\S+)\s+(\d+) ms\s+lines\s+(\d+)\s+a ms\s+(\d+).*value (-?[\d.]+)',l)
        if q: P[int(q[1])]=(float(q[6]),int(q[5]))
    return P
for m in ('columns','open'):
    R={(v,s):rd(f'lean/{v}-{m}-swap{s}.txt') for v in ('main','waiting') for s in ('','1')}
    print(m,'tick: value, value swapped, lean to fighter 0'); L={'main':[],'waiting':[]}
    for t in R['main','']:
        o=[]
        for v in L:
            a,b=R[v,''][t][0],R[v,'1'][t][0]; L[v].append((a+b)/2); o.append(f'{v} {a:+.3f} {b:+.3f} {(a+b)/2:+.3f}')
        print(' ',t,' | '.join(o))
    print('  mean lean',{v:round(sum(x)/len(x),4) for v,x in L.items()},'most',{v:max(x,key=abs) for v,x in L.items()})
A={}
for f in glob.glob('lean/w48-*'):
    m,s=re.match(r'lean/w48-(\w+-21)-\d+-swap(1?)',f).groups()
    for l in open(f):
        h=l.split('|')[0].split()
        if h and h[0]=='SAID': A[(m,int(h[1]),s)]=float(h[6])
for m in ('columns-21','pillars-21'):
    L=[(A[k]+A[(k[0],k[1],'1')])/2 for k in A if k[0]==m and k[2]=='' and (k[0],k[1],'1') in A]
    if L: n=len(L); mu=sum(L)/n; sd=(sum((x-mu)**2 for x in L)/max(1,n-1))**.5; print('waiting, 48 positions,',m,n,'mean %+.4f margin %.4f most %+.3f least %+.3f positive %d'%(mu,2*sd/n**.5,max(L),min(L),sum(x>0 for x in L)))
