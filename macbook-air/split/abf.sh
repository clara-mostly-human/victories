#!/bin/zsh
# abf.sh ROUNDS MAP LINES BIN...: src/flowwalk.rs built from different versions, run in turns
setopt NO_BG_NICE; cd /Users/me/Projects/victris/split; R=$1; M=$2; L=$3; shift 3; mkdir -p out/abf; rm -rf out/abf/*(N)
for i in {1..$R}; do for b in $@; do ./$b $M nets/w128x64.s1.json $L 5 >> out/abf/$b 2>&1; done; done
for b in $@; do python3 - $b $M <<'P'
import sys,re,statistics as st
t=open('out/abf/'+sys.argv[1]).read(); f=lambda e: sorted(float(x) for x in re.findall(e,t))
v,c,i=f(r'(\d+) ns a line'),f(r'(\d+) cycles'),f(r'(\d+) instr')
print(f"{sys.argv[2]} {sys.argv[1]:>12}: cycles a line least {c[0]:.0f}, quarter {c[len(c)//4]:.0f}, middle {st.median(c):.0f}; {st.median(i):.0f} instructions; ns least {v[0]:.0f}, middle {st.median(v):.0f}; trees", *sorted(set(re.findall(r'tree (.*)',t))))
P
done
