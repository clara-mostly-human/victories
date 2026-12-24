#!/bin/zsh
# ab.sh ROUNDS BIN...: src/walk.rs built from different trees, run in turns; the least and the middle time of each, and whether the trees are the same
setopt NO_BG_NICE; cd /Users/me/Projects/victris/split; R=$1; shift; A=(arena-21 nets/w128x64.s1.json ${LINES_:-40000} 3 ${REPS_:-3} ${FLIGHT_:-1024} ${CAP_:-1})
A+=(/private/tmp/claude-502/s/540789133633/scratchpad/tape-${LINES_:-40000}-${FLIGHT_:-1024}-${CAP_:-1})
mkdir -p out/ab; rm -rf out/ab/*(N); for i in {1..$R}; do for b in $@; do ./$b $A >> out/ab/$b 2>&1; done; done
for b in $@; do python3 - $b <<'P'
import sys,re,statistics as st
t=open('out/ab/'+sys.argv[1]).read(); f=lambda e: sorted(float(x) for x in re.findall(e,t))
v,c,i,m=f(r'(\d+) ns a line'),f(r'(\d+) cycles'),f(r'(\d+) instr'),f(r'([\d.]+) ms a move')
print(f"{sys.argv[1]:>12}: cycles a line least {c[0]:.0f}, quarter {c[len(c)//4]:.0f}, middle {st.median(c):.0f}; {i[0]:.0f} instructions; least {v[0]:.0f} ns; root moved in {m[0]} ms; trees", *sorted(set(re.findall(r'tree (.*)',t))))
P
done
