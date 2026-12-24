import re,sys,glob,collections
# rows: step; columns: map x width; mean of the two runs, with the split levels added up
T=collections.OrderedDict(); C=[]
for w in ('4096','8192'):
    for r in ('1','2'):
        m=None
        for l in open(f'out/steps04a/{w}-{r}.txt'):
            q=re.match(r'^([a-z]+)-21: microseconds',l)
            if q: m=q.group(1); continue
            q=re.match(r'^\s*([A-Za-z][A-Za-z ]*?(?: \d+)?)\s+(-?[\d.]+)\s*$',l)
            if m and q:
                k=q.group(1); v=float(q.group(2)); c=(w,m)
                if c not in C: C.append(c)
                if k.startswith('split '):
                    n=int(k[6:]); T.setdefault('split 0-31',{}).setdefault(c,{}).setdefault(r,0); T['split 0-31'][c][r]+=v
                    k='split %d-%d'%(n//8*8,n//8*8+7); T.setdefault(k,{}).setdefault(c,{}).setdefault(r,0); T[k][c][r]+=v
                else: T.setdefault(k,{}).setdefault(c,{})[r]=v
print('%-20s'%'us, runs 1/2'+''.join('%17s'%(m+' '+w) for w,m in C))
for k,d in T.items(): print('%-20s'%k+''.join('%17s'%'/'.join('%.0f'%d[c][r] for r in sorted(d.get(c,{}))) for c in C))
