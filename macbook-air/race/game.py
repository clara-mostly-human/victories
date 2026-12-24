# game.py DIR ID [N]: a position's rows and the worst columns against each side's last mix, with what is known and thought of the cells
import sys,io,contextlib
top_=int(sys.argv[2]); many=int(sys.argv[3]) if len(sys.argv)>3 else 6
with contextlib.redirect_stdout(io.StringIO()): exec(open('look.py').read().split('for i in ids:')[0])
Tn=arr('turns.bin','I')
def name(t): b=t&31; k=(t>>5)&7; return ('stay' if b==0 else 'step%d'%(b-1) if b<9 else 'dash%d'%(b-9))+['','+shot','+burst','+frost','+gun used'][k]+(' at %d,%d'%(((t>>8)&255)-64,((t>>16)&255)-64) if k in(1,3) else '')
i=top_; asked=struct.unpack_from('<2f',Q,i*N); r=dep(i)
print(i,'to go',r,'bounds',[round(B[2*i+k],3) for k in (0,1)],'ests',[round(E1[2*i+k],3) for k in (0,1)],'asked',[round(v,3) for v in asked],'hope',[round(v,3) for v in struct.unpack_from('<2f',Q,i*N+776)],'firm',list(struct.unpack_from('<2B',Q,i*N+788)),'made',u(i,772),'passes',u(i,784)); print('  ',st(i))
l=[u(i,264),u(i,268)]; LB=arr('lasts_bounds.bin','f')
def bnd(c):
    ch=C[4*c]; g=G[8*c+2]
    if ch==0xffffffff: return g,g,g,g,'-'
    if ch>=0xfffffffc: return -1000,1000,-20000,20000,{0xfffffffc:'later',0xfffffffd:'waits',0xfffffffe:'bad'}[ch]
    if ch>=num: k=n['nmax']-1-ch; return LB[2*k]+g,LB[2*k+1]+g,LB[2*k]+g,LB[2*k+1]+g,'last%d'%ch
    return B[2*ch]+g,B[2*ch+1]+g,E1[2*ch]+g,E1[2*ch+1]+g,str(ch)
for z in (0,1):
    nn=struct.unpack_from('<2H',Q,i*N+280)[z]; few=struct.unpack_from('<2H',Q,i*N+276)[1-z]; xd=struct.unpack_from('<2H',Q,i*N+296)[1-z]
    print(' side','ours theirs'.split()[z],'rows',nn,'few',few,'shots',xd,'fresh',bin(u(i,300+4*z)))
    R=[]
    for j in range(nn):
        s=u(i,8+128*z+4*j); t=struct.unpack_from('<H',Q,i*N+324+64*z+2*j)[0]; m=struct.unpack_from('<f',Q,i*N+452+128*z+4*j)[0]
        R.append((j,t,m,None if s==0xffffffff else T[4*s+2]))
        ln='   row %d %s mix %.3f used %d'%(j,name(Tn[l[z]+t]),m,Q[i*N+708+32*z+j])
        if R[-1][3] is not None:
            v=[bnd(c) for c in range(R[-1][3],R[-1][3]+few+xd)]; w=[x for x in v if x[4] not in('later',)]
            ln+=' | holds sure %.3f, no more than %.3f'%((min(x[0] for x in w),min(x[1] for x in w)) if z==0 else (-max(x[1] for x in w),-max(x[0] for x in w)))
        print(ln)
    use=[x for x in R if x[2]>0 and x[3] is not None]; col=[]
    for k in range(few+xd):
        v=[(x[2],bnd(x[3]+k)) for x in use]
        if any(b[4]=='later' for _,b in v): continue
        lo=sum(m*b[0] for m,b in v); hi=sum(m*b[1] for m,b in v)
        col.append((lo if z==0 else -hi,hi if z==0 else -lo,k,[(round(b[0],3),round(b[1],3),round(b[2],3),round(b[3],3),b[4]) for m,b in v]))
    col.sort()
    for c in col[:many]: print('      against',name(Tn[l[1-z]+G[8*(use[0][3]+c[2])+3]]),'sure %.3f most %.3f'%c[:2],c[3])
