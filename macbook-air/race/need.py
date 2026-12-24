# need.py TAG [ticks]: runs of one.sh with WAVE_COUNT=1: what the answers rest on against what was made, over the solved
import re,sys,ast
T=sys.argv[1]; D=int(sys.argv[2]) if len(sys.argv)>2 else 5
S=[];cur=None
for l in open('/Users/me/Projects/victris/race/runs/on_%s.err'%T,errors='replace'):
    if l.startswith('needed,'):
        cur=(ast.literal_eval(l[l.index('['):l.index('; no way')]),int(re.search(r'found for (\d+)',l)[1]),int(re.search(r'all (\d+)',l)[1]),int(re.search(r'worked on (\d+)',l)[1]))
    m=re.match(r'(\d+) ticks: Went \{ waves: (\d+)',l)
    if m and int(m[1])==D and cur: S.append(cur)
print(len(S),'solves of',D,'ticks: needed %d, no way found %d, positions %d, worked on %d'%(sum(sum(x[1][0] for x in s[0]) for s in S),*(sum(s[i] for s in S) for i in (1,2,3))))
for r in range(D,1,-1): print(r,'ticks: needed, own mix, by another, as it was, there are:',[sum(x[1][k] for s in S for x in s[0] if x[0]==r) for k in range(5)])
S.sort(key=lambda s:s[2])
for s in S[::max(1,len(S)//12)]: print('needed %d of %d worked on of %d'%(sum(x[1][0] for x in s[0]),s[3],s[2]))
