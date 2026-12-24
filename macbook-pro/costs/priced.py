import sys, collections
P=collections.defaultdict(dict)
for k,l in enumerate(x for x in open(sys.argv[1]) if x.startswith('PRICED')):
    w=l.split()
    if w[-1]=='none': continue
    P[(k//2)][w[3]]=(' '.join(w[4:-8]),int(w[-8]),[float(x) for x in w[-6:]])
D=collections.defaultdict(list)
for v in P.values():
    if len(v)==2 and v['0'][0]==v['0.01'][0]: D[v['0'][0]].append((v['0'],v['0.01']))
for note,l in D.items():
    d=[x for x in l if x[0][2][5]-x[0][2][4]>0.5]
    if not d: print(note,len(l),'none with a price'); continue
    m=lambda s,f: sum(f(x[s]) for x in d)/len(d)
    print('%s: %d positions, %d with prices that differ by more than 0.5 hp; lines %dk without, %dk with'%(note,len(l),len(d),m(0,lambda a:a[1])/1000,m(1,lambda a:a[1])/1000))
    print('   price of the lines at the root, hp: without %.2f (push %.2f shot %.2f air %.2f), with %.2f (push %.2f shot %.2f air %.2f)'%(m(0,lambda a:sum(a[2][:3])),*[m(0,lambda a,k=k:a[2][k]) for k in range(3)],m(1,lambda a:sum(a[2][:3])),*[m(1,lambda a,k=k:a[2][k]) for k in range(3)]))
    print('   price of the chosen turn: without %.2f, with %.2f'%(m(0,lambda a:a[2][3]),m(1,lambda a:a[2][3])))
