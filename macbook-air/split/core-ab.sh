#!/bin/zsh
setopt NO_BG_NICE
# core-ab.sh ROUNDS LINES BIN...: the core benchmark of each program by turns, on every map; least and middle cycles, instructions, and the trees
cd /Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; R=$1; L=$2; shift 2; mkdir -p out/cab
for b in $@; do : > out/cab/$b; done
for i in {1..$R}; do for b in $@; do ./$b $N ${TAPE_:-/private/tmp/claude-502/s/540789133633/scratchpad/tape256} $L ${REPS_:-5} ${SET_:-few=256} >> out/cab/$b 2>/dev/null; done; done
python3 -I - $@ <<'P'
import sys,re,statistics as st
base=None
for b in sys.argv[1:]:
    t=open('out/cab/'+b).read(); row={}
    for m,lo,mi,ins,rest in re.findall(r'^(\w+)-21: (\d+) cycles a line at least, (\d+) in the middle, (\d+) instructions; (.*)$',t,re.M): row.setdefault(m,[]).append((int(lo),int(mi),int(ins),re.search(r'tree (.*)',rest)[1],rest))
    base=base or row
    for m,v in row.items():
        lo=min(x[0] for x in v); mi=st.median(x[1] for x in v); B=base[m]
        print(f"{b:14} {m:8} least {lo:5} ({lo/min(x[0] for x in B):.3f}), middle {mi:6.0f} ({mi/st.median(x[1] for x in B):.3f}), instructions {v[0][2]:5} ({v[0][2]/B[0][2]:.3f}); trees {'as the first' if {x[3] for x in v}<={x[3] for x in B} else 'OTHERS'} {len({x[3] for x in v})}")
print(v[0][4][:140])
P
