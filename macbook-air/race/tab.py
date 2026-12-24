import re,sys
t=open('/Users/me/Projects/victris/race/runs/wv_%s.err'%(sys.argv[1] if len(sys.argv)>1 else 'b1'),errors='replace').read().split('table\n')[-1].split('\n')
for l in t[:70]:
    if not l.startswith('side') and not l.startswith('made'): break
    if l.startswith('made'): print(l); continue
    m=re.findall(r' (\S+?)=(\S+)',l); on='mix 0.000' not in l
    out=[]
    for a,b in m:
        v=b.split('[')[-1].strip(']').split(',')
        out.append((float(v[len(v)//2]) if b!='?' else 999,a,b))
    s=l.startswith('side 0'); out=[o for o in out if o[0]!=999]; out.sort(reverse=not s)
    print(l[:l.index(':')],len(m),'cells', ' '.join(a+b for _,a,b in out[:12 if on else 3]))
