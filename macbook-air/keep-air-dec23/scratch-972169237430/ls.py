import json,re,sys,collections
t=open(sys.argv[1]).read(); i=t.index('{"files"'); d,_=json.JSONDecoder().raw_decode(t[i:])
f=d['files']; print({k:v for k,v in d.items() if k!='files'}, len(f), sum(x['size_bytes'] for x in f)/1e9)
g=collections.defaultdict(lambda:[0,0,'9','0'])
for x in f:
    k=re.sub(r'\d+','#',x['path']); a=g[k]; a[0]+=1; a[1]+=x['size_bytes']; a[2]=min(a[2],x['created_at']); a[3]=max(a[3],x['created_at'])
for k,a in sorted(g.items(),key=lambda z:-z[1][1])[:60]: print(f"{a[1]/1e6:8.1f} MB {a[0]:4d} {a[2][5:16]} {a[3][5:16]} {k}")
