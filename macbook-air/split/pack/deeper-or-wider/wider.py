"""wider.py FILE...: a table from examples/wider's LOOK lines. Margins (95%) from position to position."""
import sys,math,collections
rows=collections.defaultdict(dict)
for f in sys.argv[1:]:
    for l in open(f):
        if l.startswith('LOOK '):
            p=l.split(); rows[p[1]].setdefault(int(p[2]),{})[int(p[3])]=[float(v) for v in p[4:]]
names=['one-less','many-less','one-more','many-more','many-more-two']
whole=[k for k in rows['many-more'] if all(k in rows[n] and len(rows[n][k])==2 for n in names)]
print(len(whole),'positions, both fighters')
cols=['lines','depth mean','depth 90%','moves there are','moves >=1%','moves >=5%','share top','replies met','replies >=1%','replies worth','as deep','loss']
print(f"{'':>14} "+' '.join(f'{c:>16}' for c in cols))
def stat(v):
    m=sum(v)/len(v); return m,1.96*math.sqrt(sum((x-m)**2 for x in v)/max(len(v)-1,1)/len(v))
def val(n,k,c): return (rows[n][k][0][c]+rows[n][k][1][c])/2
for n in names:
    print(f'{n:>14} '+' '.join('%16s'%('%.4g +-%.2g'%stat([val(n,k,c) for k in whole])) for c in range(12)))
print('differences, position by position')
for a,b in [('many-less','one-less'),('one-more','one-less'),('many-more-two','many-less'),('many-more-two','one-more'),('many-more','many-more-two')]:
    print(f'{a} - {b}: '+', '.join('%s %+.3g +-%.2g'%((cols[c],)+stat([val(a,k,c)-val(b,k,c) for k in whole])) for c in (1,2,4,5,6,7,8,9,10,11)))
