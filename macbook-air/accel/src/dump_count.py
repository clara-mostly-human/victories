import numpy as np,sys
d='/Users/me/Projects/victris/race/wavedump/'
S=np.fromfile(d+'states.bin',np.int32).reshape(-1,368); W=np.fromfile(d+'world_x.bin',np.uint32); n=len(W)
print(n,'states; worlds',np.unique(W&127),'seats',np.bincount((W>>8)&1),'left',np.unique(W>>9))
x=((W>>8)&1).astype(int); r=np.arange(n)
# GState: seed,rng (4 words), tick,n_proj,n_areas,next_id, zone_radius,... f[2] from word 14, 17 words each
F=S[:,14:48].reshape(n,2,17)
print('first fighters',F[0]); print('ticks',np.unique(S[:,4]),'shots',np.bincount(S[:,5]),'areas',np.bincount(S[:,6]),'zone',np.unique(S[:,8]))
np.save('/private/tmp/claude-502/s/972169237430/scratchpad/F.npy',F)
