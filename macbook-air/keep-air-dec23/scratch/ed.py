def edit(p,L):
    s=open(p).read()
    for a,b,*n in L:
        n=n[0] if n else 1
        assert s.count(a)==n,(p,s.count(a),a)
        s=s.replace(a,b)
    open(p,'w').write(s)
