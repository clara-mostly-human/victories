import re,sys
for p in sys.argv[1:]:
    T={}
    print('==',p.split('/')[-1])
    for l in open(p):
        m=re.match(r'(\w+)-21\s+(\S+)\s+round (\d): +(\d+) new.*?; +(\d+) batches or waves; +(\d+) lines dropped.*GPU at work +(\d+)%; over time (\S+) ms, (\S+) at most',l)
        if m: T.setdefault(m[2],[]).append((m[1],m[3],int(m[4])//1000,int(m[5]),int(m[6])//1000,int(m[7]),float(m[9])))
    for k,v in T.items():
        by={x[1]:[y[2] for y in v if y[1]==x[1]] for x in v}
        print('%-32s'%k,*['%s%s %d w%d d%d %d%%'%(x[0][:3],x[1],x[2],x[3],x[4],x[5]) for x in v],'mean '+'/'.join('%d'%(sum(a)/3) if len(a)==3 else '-' for a in by.values()),sep=' | ')
