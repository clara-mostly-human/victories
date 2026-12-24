#!/bin/zsh
# mix.sh BIN TICKS N TAG [args]: 20 positions of the fixed set (10 columns, 10 pillars), N together; env MOST waves, WAVE_*; what the last solve took, by part
unsetopt bgnice; cd /Users/me/Projects/victris/race
export SET=columns-21=$PWD/fixed/mix_columns-21.jsonl,pillars-21=$PWD/fixed/mix_pillars-21.jsonl
CHECK=${CHECK:-0} ./fix.sh $@
python3 - $4 <<'P'
import re,sys
for l in open('runs/fx_%s.err'%sys.argv[1]):
    m=re.match(r'(\d+) ticks: Went',l)
    if not m: continue
    g=lambda k:re.search(k+r': ([^,{}\[\]]+|\[[^\]]*\]|\w+ \{[^}]*\})',l).group(1)
    ms=eval(g('ms: \[?').strip('[]').join('[]')) if 0 else [float(x) for x in re.search(r' ms: \[([^\]]*)\]',l).group(1).split(',')]
    cells=sum(int(x) for x in re.search(r'cells: \[([^\]]*)\]',l).group(1).split(','))
    worked=sum(int(x) for x in re.search(r'worked: \[([^\]]*)\]',l).group(1).split(','))
    print('%s ticks: waves %s, %.2f s (gpu %.0f ms); ms: open %.0f, waiting %.0f in %d trips, last ticks %.0f, lists %.0f; plays %d, visits %d, lasts %s; %s'%(m.group(1),g('waves'),float(g('secs')),float(g('gpu_ms')),*ms,cells,worked,g('lasts'),re.search(r'last: (Ends \{[^}]*\})',l).group(1)))
P
