# which GPU bot was in a match between two times (seconds)
import json,sys,glob
a,b=(int(x)*1000 for x in sys.argv[1:3]); R=[]
for n in ('spy-master','shock-trooper'):
    f=sorted(glob.glob(f'/Volumes/Projects/victris/logs/{n}/{n}-202*.jsonl'))[-1]
    with open(f,'rb') as h:
        h.seek(0,2); h.seek(max(0,h.tell()-3000000)); L=h.read().split(b'\n')[1:-1]
    k=sum(1 for l in L if b'"t":"tick"' in l and a<=json.loads(l)['ts']<=b)
    if k: R.append(f'{n} had {k} turns')
print('matches beside it: '+(', '.join(R) or 'none'))
