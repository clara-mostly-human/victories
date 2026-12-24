import re,sys
L=open(sys.argv[1]).read(); i=L.index('Sort by top of stack'); rows=[]
for l in L[i:].split('\n')[1:]:
    m=re.match(r'\s+(.*?)\s+\(in (.*?)\).*?(\d+)$',l)
    if m: rows.append((int(m.group(3)),m.group(1)[:90]))
r=[x for x in rows if not any(k in x[1] for k in('psynch','semwait','__ulock','mach_msg','kevent','semaphore'))]
t=sum(x[0] for x in r); print('busy',t,'idle',sum(x[0] for x in rows)-t)
for n,f in r[:int(sys.argv[2])]: print(f"{100*n/t:5.1f}% {re.sub(r'^_RN[A-Za-z]*[0-9a-zA-Z_]*?(marshal|victris_engine|grow3)','',f)}")
