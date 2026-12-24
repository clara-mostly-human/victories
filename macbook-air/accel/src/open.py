import numpy as np
for t in ('11','22','23','24','32'):
    g=[np.fromfile(f'games/gap.{t}.{u}','<f4') for u in ('1e-4f','3e-5f','3e-4f','1e-3f')]
    o=[(np.minimum.reduce(g[:k])>0.01).sum() for k in range(1,5)]
    print('kind and tick',t,len(g[0]),'games; open after 1, 2, 3, 4 tries:',*o,'; worst left',np.minimum.reduce(g).max())
