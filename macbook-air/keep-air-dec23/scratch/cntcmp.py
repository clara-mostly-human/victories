import json,math
M='/Users/me/Projects/victris/movement-data/onepass/count/'
a,b=[json.load(open(M+f'columns-{n}.json')) for n in('sb','ours')]
N=176
for k,(lo,hi) in {'gun':(0,48),'push':(48,112),'frost':(112,176)}.items():
    for s,q in enumerate(('takes','taken')):
        r=[(a[q][i],b[q][i],a['error'][s*N+i],b['error'][s*N+i]) for i in range(lo,hi) if min(a['seen'][s*N+i],b['seen'][s*N+i])>=200]
        w=[1/(x[2]**2+x[3]**2) for x in r]; W=sum(w)
        sab=sum(u*x[0]*x[1] for u,x in zip(w,r)); saa=sum(u*x[0]**2 for u,x in zip(w,r)); sbb=sum(u*x[1]**2 for u,x in zip(w,r))
        print(k,q,len(r),'cells: goes along %.2f; own per other %.2f; mean square of the difference in its errors %.2f'%(sab/math.sqrt(saa*sbb),sab/saa,sum(u*(x[0]-x[1])**2 for u,x in zip(w,r))/len(r)))
print('frost, its owner takes: ready, 1-4, 5-7, in the air; games with songbird | own bots')
for z in range(4,16):
    f=lambda j:'  '.join('%+.2f (%.2f)'%(j['takes'][112+c*16+z],j['error'][112+c*16+z]) for c in range(4))
    print(['1-2','3-4','5-7','8+ '][z%4],['ready','1-6','7-9','10-11'][z//4],f(a),'|',f(b))
