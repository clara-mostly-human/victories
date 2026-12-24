import re,glob,statistics as st
R=re.compile(r'^\s*(\d+) \S+\s+(\d+) ms  lines\s+(\d+).*?asked for\s+(\d+).*?walks\s+([\d.]+).*?stopped\s+(\d+).*?batches\s+(\d+) of\s+(\d+).*?waited (\d+)%')
rows={}
for f in sorted(glob.glob('speed/*-[12].txt')):
    v,name,r=re.match(r'speed/(\w+)-(.*)-([12])\.txt',f).groups()
    L=[tuple(float(x) for x in m.groups()) for m in map(R.match,open(f)) if m]
    if L: rows.setdefault((name,v),[]).append([st.mean(x[i] for x in L) for i in range(2,9)]+[len(L)])
ORDER={'plain':0,'t64':1,'t256':2,'t1024':3}
print('%-14s %-8s %5s %9s %10s %6s %9s %8s %10s %7s'%('turns','program','turns','lines','positions','walks','stopped','batches','a batch','waits'))
for (n,v),x in sorted(rows.items(),key=lambda a:(a[0][0],ORDER.get(a[0][1],9))):
    m=[st.mean(y[i] for y in x) for i in range(8)]
    print('%-14s %-8s %5d %9d %10d %6.2f %9d %8d %10.0f %6.0f%%  runs %d'%(n,v,m[7],m[0],m[1],m[2],m[3],m[4],m[1]/m[4],m[6],len(x)))
