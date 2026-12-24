# split.py BIN LOOKFILE..: the search thread's samples as pieces of a line's work
import subprocess,sys,collections,re
binp=sys.argv[1]; D=__import__('glob').glob(binp+'.dSYM/Contents/Resources/DWARF/*')[0]
tot=collections.Counter(); order=['picking: the best turn of both lists','picking: visits and averages on the way','finding the next position in the table','a new position: its place in the table','writing results back, up the way','taking stopped lines back','what an answer brings (lists, table)','starting a line','putting a batch together','moving the store together','Metal: writing the batch down, handing it over','Metal: looking whether an answer is there','the rest (root, turns, game)']
def cat(f,lr):
    out=f[-1]
    inn=f[0]
    s=set(f)
    if 'gs_flow_keep' in s or 'flow_keep' in s or 'gs_flow_keep' in lr or 'flow_forget' in s: return 9
    if 'gm_poll' in s or lr.startswith('gm_poll') or 'back' in s: return 11
    if s&{'gm_go','encode','gm_ready','gm_worked'} or lr.startswith(('gm_go','encode')): return 10
    if 'flow_new' in s or 'flow_kid' in s and 'flow_keep' not in s: return 3
    if 'flow_batch' in s or 'gs_flow_batch' in s: return 8
    if 'flow_unstop' in s: return 5
    if 'flow_best' in s: return 0
    if s&{'flow_next','flow_look','flow_free','flow_is'}: return 2
    if 'flow_end' in s: return 4
    if 'flow_begin' in s or 'flow_down' in s \
        and not s&{'flow_share','flow_on','flow_follow','flow_there','flow_end'}: return 7
    if 'flow_settle' in s or 'gs_flow_settle' in s: return 4 if 'flow_as' in s else 6
    if 'flow_share' in s: return 0 if s&{'best','more','open','pick'} else 1
    if s&{'flow_on','flow_there','flow_walk','flow_enter','flow_follow'}: return 1
    if any(x.startswith('0x') for x in f[:1]): return 10
    return 12
for path in sys.argv[2:]:
    pcs=[l.split() for l in open(path)]; uniq=sorted({x for p in pcs for x in p})
    open('/tmp/split.addr','w').write('\n'.join(uniq))
    o=subprocess.run(['atos','-arch','arm64','-i','-o',D,'-f','/tmp/split.addr'],capture_output=True,text=True).stdout
    blocks=[b.strip().split('\n') for b in o.strip('\n').split('\n\n')]; assert len(blocks)==len(uniq)
    w={u:[re.split(r'[ (]',x)[0] for x in b] for u,b in zip(uniq,blocks)}
    c=collections.Counter(cat(w[p],w[q][-1]) for p,q in pcs)
    other=collections.Counter(w[p][0]+'<'+w[p][-1] for p,q in pcs if cat(w[p],w[q][-1])==12)
    n=len(pcs); print(path.split('.')[-1],n,'samples')
    for k,name in enumerate(order): print(f'  {100*c[k]/n:5.1f}%  {name}')
    print('   rest:',other.most_common(6))
