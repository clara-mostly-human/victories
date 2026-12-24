import json,runpy,sys,random
m=runpy.run_path('colsum.py'); ids,C,G=m['ids'],m['C'],m['G']
need=[i for i in ids if (i,5) not in C and ((i,5) not in G or G[(i,5)][2])]
need4=[i for i in ids if i not in need and (i,4) not in C and ((i,4) not in G or G[(i,4)][2])]
L={str(json.loads(l)['game']):l for l in open('setups/in1/setups-columns-12hp-check5.jsonl')}
open('runs/left5.jsonl','w').writelines(L[i] for i in need)
open('runs/left5_rev.jsonl','w').writelines(L[i] for i in need[::-1])
open('runs/left4.jsonl','w').writelines(L[i] for i in need4)
random.seed(5); s=[i for i in ids if (i,5) in G and not G[(i,5)][2] and (i,5) not in C]; s=random.sample(s,200)
open('runs/chk5.jsonl','w').writelines(L[i] for i in s)
print(len(need),len(need4),len(s))
