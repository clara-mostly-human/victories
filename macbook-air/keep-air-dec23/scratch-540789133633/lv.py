import json,sys,glob,collections
for f in sys.argv[1:]:
    c=collections.Counter(); ch=[]
    for l in open(f,errors='replace'):
        try: v=json.loads(l)
        except: continue
        s=v.get('solver') if isinstance(v,dict) else None
        if s is not None:
            c[s.get('ticks')]+=1
            if s.get('changed'): ch.append({k:v[k] for k in v if k not in('table',)})
        pass
    print(f.split('/')[-1],'solver lines by ticks',dict(c),'changed',len(ch))
    for x in ch: print(str(x)[:900])
