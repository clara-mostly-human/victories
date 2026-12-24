import sys,io,contextlib
with contextlib.redirect_stdout(io.StringIO()): exec(open('spent.py').read())
# subtree cost: distribute by first worked parent
def rows(i,z):
    nn=struct.unpack_from('<2H',Q,i*N+280)[z]; few=struct.unpack_from('<2H',Q,i*N+276)[1-z]; xd=struct.unpack_from('<2H',Q,i*N+296)[1-z]
    for j in range(nn):
        s=u(i,8+128*z+4*j)
        if s==0xffffffff: continue
        at=T[4*s+2]
        yield j,struct.unpack_from('<H',Q,i*N+324+64*z+2*j)[0],struct.unpack_from('<f',Q,i*N+452+128*z+4*j)[0],range(at,at+few+xd),few
def kids(i):
    for z in (0,1):
        for j,t,m,cs,few in rows(i,z):
            for c in cs:
                if C[4*c]<0xfffffffc and C[4*c]<num: yield C[4*c]
def cost(i):
    seen={i}; st=[i]; tot=0
    while st:
        k=st.pop()
        b=u(k,792)
        if u(k,772)==0 and b!=0xffffffff and b not in seen: seen.add(b); st.append(b); continue
        if u(k,772)==0: continue
        for z in (0,1):
            for j,t,m,cs,few in rows(k,z): tot+=sum(C[4*c]!=0xfffffffc for c in cs)
        for c in kids(k):
            if c not in seen: seen.add(c); st.append(c)
    return tot
top=n['depth']
print('root bounds',B[0],B[1])
for z in (0,1):
    print('side','ours theirs'.split()[z])
    for j,t,m,cs,few in rows(0,z):
        ch=[C[4*c] for c in cs if C[4*c]<num]; wk=[c for c in set(ch) if u(c,772)]
        lo=min([B[2*c]+G[8*k+2] if z==0 else -(B[2*c+1]+G[8*k+2]) for k in cs for c in [C[4*k]] if c<num] or [0])
        print(' row',j,'turn',t,'mix %.3f'%m,'cells',len(ch),'worked kids',len(wk),'holds %.2f'%lo,'subtree plays (with what others share)',cost_ if (cost_:=sum(0 for _ in wk)) else '')
wk=[i for i in range(num) if dep(i)==top-1 and u(i,772)]
L=[]
for i in wk:
    p=(i,0) in need[top-1] or (i,1) in need[top-1]
    L.append((cost(i),i,p,round(B[2*i],2),round(B[2*i+1],2),u(i,784),S[i*Z+4],S[i*Z+5],struct.unpack_from('<2H',Q,i*N+280)))
L.sort(reverse=True)
print('worked with',top-1,'to go',len(L),'needed',sum(l[2] for l in L)); 
for l in L[:25]: print(l)
print('...'); 
for l in [l for l in L if l[2]][:10]: print(l)
