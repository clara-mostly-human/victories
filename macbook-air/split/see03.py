# lines dropped and waves, by setting and position, of the choices run
import re,sys,glob,collections
d=collections.defaultdict(dict)
for f in glob.glob('out/choices03-*-*.txt'):
    for l in open(f):
        if l.startswith('TOLD'):
            w=l.split(); v=dict(zip(w[3::2],w[4::2]))
            m=re.search(r'waves (\d+) .*met (\d+) capped (\d+)',l); d[w[1]][int(w[2])]=[int(x) for x in m.groups()]
for n,p in d.items():
    met=sorted((v[1],k) for k,v in p.items()); wav=sorted(v[0] for v in p.values())
    big=[(k,round(v[1]/655e3,1)) for k,v in sorted(p.items()) if v[1]>65500]
    print(f"{n:<22} {len(p):>3} positions; waves: middle {wav[len(wav)//2]}, mean {sum(wav)/len(wav):.0f}, most {wav[-1]}; more than 10% dropped as met at {len(big)}: (position, times the lines counted) {big}")
