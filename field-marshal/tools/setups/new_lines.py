# lines of a finished file that come from the last spreading only. args: LEAST FILE OUT, then results of that spreading. Appends to OUT.
import sys,json,hashlib
least,F,out=float(sys.argv[1]),sys.argv[2],sys.argv[3]; I=set()
for p in sys.argv[4:]:
    for l in open(p):
        b=json.loads(l)
        if 'stat' in b: continue
        for o in b['ok']:
            if o[2]>=least-0.1: I.add(hashlib.sha1(json.dumps([tuple(b['pl']),tuple(o[0]),tuple(o[1])]).encode()).hexdigest()[:10])
n=k=0
with open(out,'a') as w:
    for l in open(F):
        n+=1
        if l[7:17] in I: w.write(l); k+=1
print(F,n,'lines,',k,'new, of',len(I),'keys')
