import json,sys,re
T=sys.argv[1]; seen=set()
for l in open(T,errors='replace'):
    for m in re.finditer(r'(.{260})(pillars-21-train|columns-21-train-more|columns-21-g\*|az-train|lessons-cpu-fast|34 columns)(.{420})',l):
        s=m.group(0)
        if '"path' in s or 'size_bytes' in s: continue
        k=re.sub(r'\W','',s)[200:300]
        if k in seen: continue
        seen.add(k); print('*',s.replace('\\n',' ')); 
    if len(seen)>14: break
