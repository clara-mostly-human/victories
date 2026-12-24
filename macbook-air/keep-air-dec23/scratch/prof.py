import re,sys
f='/Users/me/Projects/victris/race/runs/al_%s.err'%sys.argv[1]; n=int(sys.argv[2]) if len(sys.argv)>2 else 30
t=open(f,errors='replace').read()
W=K=0
for l in t.split('\n'):
    m=re.match(r'(\d+) ticks: Went',l)
    if m:
        g=lambda x:re.search(r'\b'+x+r': (\[[^\]]*\]|[\d.]+)',l)
        W+=float(g('waves')[1]); K+=sum(int(x) for x in g('worked')[1][1:-1].split(','))
l=[l for l in t.split('\n') if 'by kernel' in l][-1]
v=[(a,float(b),int(c)) for a,b,c in re.findall(r'(\S+) ([\d.]+) ms (\d+) runs',l)]
s=sum(x[1] for x in v); print('waves',W,'worked',K,'a wave %.0f'%(K/W),'| ms a wave %.2f'%(s/W),'runs a wave %.0f'%(sum(x[2] for x in v)/W))
for a,b,c in sorted(v,key=lambda x:-x[1])[:n]: print('%-14s %7.1f us a wave %5.1f%%  %5.1f runs a wave %6.1f us'%(a,1000*b/W,100*b/s,c/W,1000*b/c))
