import json,sys
s={}
for l in open(sys.argv[1]):
    d=json.loads(l)
    for r in d['rows']:
        if 'worth' in r and 'd' in r: a=s.setdefault(r['d'],[]); a.append(r['secs'])
for k,v in s.items(): v.sort(); print(k,'ticks:',len(v),'solved, mean',round(sum(v)/len(v),4),'median',round(v[len(v)//2],4),'max',round(v[-1],2),'sum',round(sum(v),1))
