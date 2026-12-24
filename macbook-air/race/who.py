# who.py DIR ID..: which cells of which rows lead to a position
import sys,io,contextlib
ids=[int(a) for a in sys.argv[2:]]
with contextlib.redirect_stdout(io.StringIO()): exec(open('five.py').read())
Tn=arr('turns.bin','I')
def name(t): b=t&31; k=(t>>5)&7; return ('stay' if b==0 else 'step%d'%(b-1) if b<9 else 'dash%d'%(b-9))+['','+shot','+burst','+frost','+gun used'][k]+(' at %d,%d'%(((t>>8)&255)-64,((t>>16)&255)-64) if k in(1,3) else '')
for i in range(num):
    if not u(i,772): continue
    for z in (0,1):
        for j,t,m,cs,few in rows(i,z):
            for n_,c in enumerate(cs):
                if C[4*c] in ids:
                    w=G[8*c+3]; l=[u(i,264),u(i,268)]
                    print(C[4*c],'from',i,'to go',dep(i),'row of','ours theirs'.split()[z],j,name(Tn[l[z]+t]),'mix %.3f'%m,'against',name(Tn[l[1-z]+w]),'gain',G[8*c+2],'xcell' if n_>=few else '','bounds',[round(B[2*i+k],2) for k in (0,1)])
