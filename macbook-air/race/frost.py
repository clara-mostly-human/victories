import sys,io,contextlib
with contextlib.redirect_stdout(io.StringIO()): exec(open('proof.py').read())
A=defaultdict(Counter); fr=set()
for i in range(num):
    r=dep(i); np,na=S[i*Z+4],S[i*Z+5]
    k=('frost' if na else 'none')+('+shots' if np else '')
    A[r][k]+=1
    if (i,0) in need[r] or (i,1) in need[r]: A[r]['proof '+k]+=1
    if u(i,772): A[r]['worked '+k]+=1
    if na:
        # the areas start after 104-? : find by layout: WvState head 12, fighters 36, shots 12*8.. 
        pass
for r in sorted(A): print(r,dict(A[r]))
