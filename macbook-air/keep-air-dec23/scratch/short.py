import sys,re
for f in sys.argv[1:]:
    print('==',f.split('/')[-1])
    L=open(f).read().split('\n')
    for i,l in enumerate(L):
        m=re.match(r'(\d to \d) apart, our dash (\d+) to (\d+): (\d+) boards; off us by the rule ([\d.]+) \((.*?)\), really ([\d.]+); off songbird ([\d.]+) \((.*?)\), really ([\d.]+)',l)
        if not m or m[1]=='1 to 2' or m[2] in '14': continue
        w=next(x for x in L[i+1:i+8] if 'after so many' in x)
        x=[y for y in w.split('really: ')[1].split('; ') if y.split(':')[0] in('4','12')]
        print(f'  {m[1]} apart, dash {m[2]}-{m[3]}: off us {m[5]} ({re.sub("[a-z ]","",m[6])}) really {m[7]}; off them {m[8]} really {m[10]}; net {float(m[8])-float(m[5]):+.2f} really {float(m[10])-float(m[7]):+.2f}; where {" | ".join(x)}')
