import sys,json,glob,collections
d=sys.argv[1]; f=sorted(glob.glob(d+'/*.jsonl'))
x=[json.loads(l) for l in open(f[0])]
print(len(x),str(x[0])[:300]); print(str(x[100])[:1200]); print(str(x[-1])[:600])
