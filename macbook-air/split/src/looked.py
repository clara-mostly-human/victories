# looked.py BIN LOOKFILE..: where the samples of the search thread are, by function (inlined ones too) and by line
import subprocess,sys,collections,re
binp=sys.argv[1]
for path in sys.argv[2:]:
    pcs=[l.split() for l in open(path)]
    n=len(pcs); uniq=sorted({p for p,_ in pcs}|{q for _,q in pcs})
    open('/tmp/looked.addr','w').write('\n'.join(uniq))
    out=subprocess.run(['atos','-i','-arch','arm64','-o',__import__('glob').glob(binp+'.dSYM/Contents/Resources/DWARF/*')[0],'-f','/tmp/looked.addr'],capture_output=True,text=True).stdout
    blocks=[b.strip().split('\n') for b in out.strip('\n').split('\n\n')]
    assert len(blocks)==len(uniq),(len(blocks),len(uniq))
    where=dict(zip(uniq,blocks))
    def name(l): return re.sub(r' \(in .*?\)','',l)
    fun=collections.Counter(); lines=collections.Counter(); outer=collections.Counter()
    for pc,lr in pcs:
        b=where[pc]
        chain=[name(x) for x in b]
        f=[c.split('(')[0].split(' ')[0] for c in chain]
        g=[x for x in f if x.startswith('flow_') or x.startswith('gs_flow') or x.startswith('gm_')]
        key=g[0] if g else 'other: '+f[-1][:60]+' < '+name(where[lr][-1]).split('(')[0][:50]
        if f[0].startswith('0x'): key='system < '+name(where[lr][-1]).split('(')[0][:50]
        fun[key]+=1
        outer[(g or f)[-1]]+=1
        loc=[re.search(r'\(([^()]*:\d+)\)$',c) for c in chain]
        inner=next((l[1] for l,c in zip(loc,f) if l and re.search(r'flow\.h|tree\.h|shim|cpu\.cpp|flow\.rs|gpu\.rs',l[1])),None)
        lines[(g[0] if g else key[:40],inner)]+=1
    print(f'=== {path}: {n} samples')
    for k,v in outer.most_common(9): print(f'  outer {100*v/n:5.1f}%  {k}')
    for k,v in fun.most_common(22): print(f'  {100*v/n:5.1f}%  {k}')
    if path==sys.argv[2]:
        for k,v in lines.most_common(45): print(f'    {100*v/n:5.1f}%  {k[0]}  {k[1]}')
