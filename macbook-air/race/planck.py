# planck.py FILE...: does each plan of the positions WAVE_FOUND wrote stand somewhere (or dash) in every tick?
import json,re,sys,collections
for f in sys.argv[1:]:
    n=0; bad=collections.Counter(); ex=[]
    for l in open(f):
        j=json.loads(l); a=j['about'].split(' BASE')[0]; m=re.search(r'fields (\[\[.*?\]\])',a)
        if not m: continue
        n+=1
        for z,t in enumerate(json.loads(m[1])):
            for k,s in enumerate(t):
                p=sum(float(x) for x in re.findall(r'-?\d+,-?\d+:([\d.]+)',s)); d=re.search(r'#226:(\d+)',s); p+=(int(d[1])/43690 if d else 0)
                if p<0.95:
                    st=re.search(r'odds \[\[(\d+)[^\]]*\], \[(\d+)',a); bad[j['r'],z,k,'made '+re.search(r'made (\d+)',a)[1],'odds' if int(st[z+1]) else 'none']+=1
                    if len(ex)<3: ex.append(a[:900])
    print(f,n,'positions',dict(bad.most_common(12)))
    for e in ex[:int(1)]: print('   ',e)
