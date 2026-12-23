"""pack.py MODEL.txt OUT: LightGBM's trees as `Patterns::read` has them (MAP.patterns in the folder of the tables)."""
import sys,struct
out=open(sys.argv[2],'wb'); n=0
def put(d):
    k=int(d['num_leaves']); f=lambda key,t: [t(x) for x in d.get(key,'').split()]
    out.write(struct.pack('<H',k))
    for w,l,r,t in zip(f('split_feature',int),f('left_child',int),f('right_child',int),f('threshold',float)):
        a=struct.unpack('<f',struct.pack('<f',min(t,3e38)))[0]   # (the numbers of a position are 32 bits wide too: the nearest threshold that is not over it)
        if a>t: a=struct.unpack('<f',struct.pack('<I',struct.unpack('<I',struct.pack('<f',a))[0]+(-1 if a>0 else 1)))[0]
        out.write(struct.pack('<Hhhf',w,l,r,a))
    out.write(struct.pack(f'<{k}f',*f('leaf_value',float)))
d=None
for l in open(sys.argv[1]):
    l=l.strip()
    if l.startswith('Tree='):
        if d: put(d); n+=1
        d={}
    elif l=='end of trees': put(d); n+=1; break
    elif d is not None and '=' in l: a,b=l.split('=',1); d[a]=b
print(n,'trees',out.tell(),'bytes')
