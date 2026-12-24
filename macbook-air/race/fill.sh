#!/bin/zsh
# fill.sh NAME BIN SECS LIST SOLVES MILLS QOS [args]: a run for so many seconds, then what the feeding threads and the GPU did in it
cd /Users/me/Projects/victris/race; n=$1; b=$2; secs=$3; l=$4; s=$5; m=$6; q=$7; shift 7
rm -f runs/$n.jsonl
MILL_LOG=1 bin/fed/grow3-$b --list g5.txt --ticks $l --ticks-order 1 --maxdist 6 --max 4 --bound 1 --slabs 0 --vs songbirdx_com --one-bits 23 --near-bits 21 --entries 6000000 --budget 600 --mills $m --mill-qos $q --mill-solves $s --mill-trust 1000 --out runs/$n.jsonl "$@" > /dev/null 2> runs/$n.err &
p=$!; sleep $secs; kill $p 2>/dev/null; wait $p 2>/dev/null
python3 - $n $m <<'P'
import re,sys
n,m=sys.argv[1],int(sys.argv[2]); g=t=c=k=there=w=0
L=[l for l in open(f'runs/{n}.err') if ' s: gpu' in l and not l.strip().startswith('10 s')]
for l in L:
    a=re.search(r'gpu (\d+)%, thread (\d+)% \((\d+)% on a core\), (\d+) trips/s, (\d+) k games of 2 ticks, (\d+) at a time',l); g+=int(a[1]); t+=int(a[2]); c+=int(a[3]); k+=int(a[5]); there+=int(a[6])
if L:
    x=len(L)/m
    print(f'{n}: {m} feeding, over {10*x:.0f} s: gpu {g/x:.0f}%, feeders with work {t/x:.0f}%, on a core {c/x:.0f}%, {k/x/10:.0f} k two-tick games/s, {there/x:.0f} there at a time, {c/x*10/1e2/(k/x)*1e3:.1f} us of core each')
P
