import numpy as np, sys
for t in sys.argv[1:]:
    b=open(f'out/take/{t}/b93.bin','rb').read(); d=np.frombuffer(b,'<u8',(len(b)-8)//32*4,8).reshape(-1,4)
    d=d[d[:,1]!=0]; a=d[:,1]
    nb0,nb1,nt0,nt1=(a>>32)&255,(a>>40)&255,(a>>48)&65535,(d[:,2]>>48)&65535
    q=lambda v:' '.join(f'{x:.0f}' for x in np.percentile(v,[10,50,90,99,100]))
    print(t,len(d),'stands; bodies',q(np.r_[nb0,nb1]),'turns',q(np.r_[nt0,nt1]),'mean',np.r_[nb0,nb1].mean().round(1),np.r_[nt0,nt1].mean().round(1),'pairs mean',(nb0*nb1).mean().round(1))
