import json,os,hashlib,sys
m=sys.argv[1]; M=os.path.expanduser('~/Projects/victris/movement-data/onepass/')
cases=[f'{a},{b}' for a in ('0','0.12','0.25') for b in ('0','0.12','0.25','0.75') if (a,b)!=('0','0')]
sizes=set(); h={}
for c in cases:
    for k in ('one','both'):
        b=open(f'{M}h/{m}-{c}-{k}-0.add','rb').read(); h[f'{c}-{k}']=hashlib.sha256(b).hexdigest(); sizes.add((k,len(b)))
j=json.load(open(M+'8/up/columns-8e-health.json'))
j['map']=m+'-21'; j['what']=j['what'].replace('columns-8e',m+'-8e'); j['files']=j['files'].replace('columns-8e',m+'-8e')
j['between']='For shares between these add the four cases around it, each by how near it is (as between points on a map). Checked on columns, not on this map: there it was off by 0.2 to 0.5 hp on average, at most 4.0.'
j['more']=j['more'].replace('the table is the same to the byte','on columns the table was the same to the byte')
j['bytes']={k:n for k,n in sizes}; j['sha256']=h
json.dump(j,open(f'{M}8/up/{m}-8e-health.json','w'),indent=1); print(m,len(h),sizes)
