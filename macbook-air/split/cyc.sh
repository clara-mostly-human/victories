#!/bin/zsh
# cyc.sh NAME BIN BIN..: the programs that count cycles by turns, twice each; then the averages
N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; cd /Users/me/Projects/victris/split; O=out/sj/$1; shift
for r in 1 2; do for b in $@; do perl -e 'alarm 25; exec @ARGV' ./$b $N 300 100 500000 8 2w2048f512 2> $O-$b-$r.err > $O-$b-$r.txt; done; done
python3 -I - $O $@ <<'P'
import re,sys,statistics as st
for b in sys.argv[2:]:
    r=[]
    for k in (1,2):
        for l in open(f'{sys.argv[1]}-{b}-{k}.err'):
            m=re.match(r'KEEP join \d of (\d+) stay (\d+): ([\d.]+) Mcycles, ([\d.]+) ms of the core, ([\d.]+) ms in all, ([\d.]+) GHz',l)
            if m: r.append(tuple(map(float,m.groups())))
    c=[x[2]*1e6/x[0] for x in r]
    print(b,len(r),'moves; of',round(st.mean(x[0] for x in r)),'stay',round(st.mean(x[1] for x in r)),'| Mcycles %.1f | cycles a place %.0f +- %.0f | ms of the core %.1f, in all %.1f | GHz %.2f'%(st.mean(x[2] for x in r),st.mean(c),1.96*st.stdev(c)/len(c)**.5,st.mean(x[3] for x in r),st.mean(x[4] for x in r),st.mean(x[5] for x in r)))
P
