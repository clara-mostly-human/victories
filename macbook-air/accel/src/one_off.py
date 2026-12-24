import sys; sys.argv=['x']; sys.path.insert(0,'/Users/me/Projects/victris/accel/src')
import numpy as np, mixes as M
D='/Users/me/Projects/victris/race/wavedump2/'; w=np.fromfile(D+'worth.bin',np.float32); W=np.fromfile(M.R+'waits.raw',np.uint32).reshape(-1,4); V=np.fromfile(M.R+'worth.raw',np.float32).reshape(-1,2)
at={}
for i in range(M.no): at[int(np.frombuffer(M.O[i][:4].tobytes(),np.uint32)[0])]=i
for s in (64,157):
    i=at[int(W[s,0])]; C,lo,hi,sh,f,g,S=M.game(i); print(s,'cpu',w[s],'gpu',V[s],'game',g,'shift',W[s,2])
    print('ours',S[0]); print('theirs',S[1]); print(C)
