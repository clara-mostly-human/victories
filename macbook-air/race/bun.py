import re,sys
for f in sys.argv[1:]:
    n=[0]*6; hard=[]
    for l in open(f'runs/{f}.err'):
        if not l.startswith('BUNDLES'): continue
        m=re.search(r'BUNDLES (\d+): (\d+) ticks, tick (\d+) worth (\S+), (\d+) shots \((\d+) ruled out alone.*?mixes (\[.*?\]), asked (\d+) groups (\[.*?\]), ruled out by size (\[.*?\]); positions (\d+) alone, (\d+) by',l)
        k,d,t,v,shots,al,mix,asked,g,o,pa,pg=m.groups()
        if int(shots)==0: continue
        n[0]+=1; n[1]+=int(shots); n[2]+=int(asked); n[3]+=int(pa); n[4]+=int(pg); n[5]+=int(al)
        hard.append((int(asked)/int(shots),t,v,shots,asked,mix))
    hard.sort(reverse=True)
    print(f,'positions with shots',n[0],'shots',n[1],'groups asked',n[2],'x%.1f'%(n[1]/max(n[2],1)),'children: alone',n[3],'by groups',n[4],'x%.1f'%(n[3]/max(n[4],1)),'ruled out alone',n[5]); print('  worst',hard[:4])
