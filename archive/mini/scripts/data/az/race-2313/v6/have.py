import json,sys
ks=set(open(sys.argv[1]).read().split('\n'))-{''}
n=0
try:
    for l in open(sys.argv[2]):
        try: d=json.loads(l)
        except: continue
        if f"{d['g']} {d['t']} {d['x']}" in ks: n+=1
except FileNotFoundError: pass
print(n)
