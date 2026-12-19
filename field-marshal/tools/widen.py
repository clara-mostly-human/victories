# widen.py IN.json OUT.json H1 H2: a net with larger hidden layers that computes the same function
# (old weights copied; a new first-layer unit gets small random incoming weights and zero outgoing; a new second-layer unit gets small
# random incoming weights from all first-layer units and zero outgoing weights to the value and the move outputs).
import json,random,sys
random.seed(7)
n=json.load(open(sys.argv[1])); H1,H2=int(sys.argv[3]),int(sys.argv[4])
I,h1,h2,C=n['in'],n['h1'],n['h2'],n['classes']; w=n['w']
def lay(I,h1,h2):
    t1=0;b1=t1+I*h1;t2=b1+h1;b2=t2+h1*h2;vw=b2+h2;vb=vw+h2;tp=vb+1;pb=tp+h2*C
    return dict(t1=t1,b1=b1,t2=t2,b2=b2,vw=vw,vb=vb,tp=tp,pb=pb,len=pb+C)
o=lay(I,h1,h2); L=lay(I,H1,H2); assert len(w)==o['len']
W=[0.0]*L['len']; r=lambda s: random.uniform(-s,s)
for i in range(I):
    for j in range(H1): W[L['t1']+i*H1+j]= w[o['t1']+i*h1+j] if j<h1 else r(0.1)
for j in range(h1): W[L['b1']+j]=w[o['b1']+j]
for i in range(H1):
    for k in range(H2):
        if i<h1 and k<h2: v=w[o['t2']+i*h2+k]
        elif k>=h2: v=r(0.15)
        else: v=0.0
        W[L['t2']+i*H2+k]=v
for k in range(h2):
    W[L['b2']+k]=w[o['b2']+k]; W[L['vw']+k]=w[o['vw']+k]
    for c in range(C): W[L['tp']+k*C+c]=w[o['tp']+k*C+c]
W[L['vb']]=w[o['vb']]
for c in range(C): W[L['pb']+c]=w[o['pb']+c]
m=dict(n); m['h1']=H1; m['h2']=H2; m['w']=W
json.dump(m,open(sys.argv[2],'w')); print('wrote',sys.argv[2],len(W))
