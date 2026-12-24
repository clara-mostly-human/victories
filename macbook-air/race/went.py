# went.py TAG..: what each depth of a run came to, short
import re,sys,json,os
for t in sys.argv[1:]:
    b='/Users/me/Projects/victris/race/runs/wv_%s'%t
    rows={}
    try:
        for l in open(b+'.jsonl'):
            j=json.loads(l); rows.setdefault(j['d'],[]).append((round(j['lo'],3),round(j['hi'],3)))
    except FileNotFoundError: pass
    for l in open(b+'.err',errors='replace'):
        if 'WRONG' in l or 'panick' in l or l.startswith('wave:'): print(t,l[:400].strip())
        m=re.match(r'(\d+) ticks: Went \{ waves: (\d+), gpu_ms: ([\d.]+), secs: ([\d.]+), (?:ms: \[[^]]*\], )?nodes: \[([^]]*)\], cells: \[([^]]*)\]',l)
        if m:
            d=int(m[1]); n=[int(x) for x in m[5].split(',')]; c=[int(x) for x in m[6].split(',')]
            w=re.search(r'wrong: \[([^]]*)\]',l)[1]; k=re.search(r'hinted: (\d+)',l)[1]; ls=re.search(r'lists: (\d+), turns: (\d+)',l)
            r=rows.get(d,[]); op=sum(1 for a,b_ in r if b_-a>2*float(os.environ.get("EPS","0.01"))*(1+0.8*(d-2))+0.0001)
            print(t,d,'ticks: waves',m[2],'gpu ms',round(float(m[3]),1),'s',round(float(m[4]),2),'last',n[1],'nodes',sum(n[2:]),'cells',sum(c),'hinted',k,'lists',ls[1],'turns',ls[2],'wrong',w,'open',op,'of',len(r),*(['shelf had',h[1],'kept',h[2]] if (h:=re.search(r'had: \[([^]]*)\], kept: \[([^]]*)\]',l)) else []))
            print('   ',r)
