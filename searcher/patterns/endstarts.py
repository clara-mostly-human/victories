# endstarts.py: starts for the end of a game: of each game the first tick with both sides at 10 to 40 hp and at most 12 apart (ladder's games on columns)
import numpy as np
W=90; a=np.memmap('/dev/shm/games4.f32',dtype=np.float32,mode='r'); a=a[:len(a)//W*W].reshape(-1,W)
g=np.asarray(a[:,0]).astype(int);t=np.asarray(a[:,1]).astype(int);u=np.asarray(a[:,4+31]);v=np.asarray(a[:,4+41])
ok=np.where((np.minimum(u,v)>=10)&(np.maximum(u,v)<=40)&(abs(u-v)<=12)&(t<560))[0]
first={}
for i in ok:
    if g[i] not in first or t[i]<first[g[i]]: first[g[i]]=t[i]
G=open('key/pat/games.list').read().split('\n'); r=np.random.default_rng(11); k=np.array(sorted(first)); r.shuffle(k)
print(len(k),'games; tick',np.percentile([first[x] for x in k],[10,50,90]))
open('end/low.txt','w').write(''.join('%s\t%d\n'%(G[x],first[x]) for x in k[:600]))
