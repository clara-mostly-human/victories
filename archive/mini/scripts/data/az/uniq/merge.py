import array,heapq
for kind in ('all','near'):
    arrs=[]
    for m in ('arena-21','columns-21','pillars-21'):
        a=array.array('Q'); 
        with open(f'{m}.{kind}','rb') as f: a.frombytes(f.read())
        arrs.append(a)
    n=0; last=None
    for k in heapq.merge(*arrs):
        if k!=last: n+=1; last=k
    print(kind,'distinct over all maps',n, flush=True)
