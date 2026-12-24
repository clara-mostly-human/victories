#!/bin/zsh
# chain2.sh: open map costly lines 1500..2050 not done yet (73ca0a30f, 10 s), then columns lines 1..2129 at 6 ticks (10 s)
setopt NO_BG_NICE
F=/Users/me/Projects/victris/fill; export BIN=$F/grow3-73ca0a30f BUDGET=10; A=$F/arena
python3 $F/tools/costly_lists.py $A/costly/arena.txt 2050 rest $A/costly/arena-to-2050.txt $A/costly-arena5-1500.jsonl $A/costly-arena5-1500-73ca.jsonl
# keep only lines from 1500 on (lines before 1500 belong to the M1 Max)
python3 - <<'P'
A='/Users/me/Projects/victris/fill/arena/costly/'
mine=set(tuple(l.split()[:2]) for l in open(A+'arena.txt').readlines()[1499:2050])
rest=[l for l in open(A+'arena-to-2050.txt') if tuple(l.split()[:2]) in mine]
open(A+'arena-to-2050.txt','w').writelines(rest); print(len(rest),'open-map lines left in 1500..2050')
P
$F/costly5b.sh arena arena-oldest-first.txt costly/arena-to-2050.txt arena5.store costly-arena5-1500-73ca-b ${THREADS:-6}
MAX=6 $F/costly5b.sh columns columns.txt costly/columns-1-2129.txt columns5.store costly-columns6 ${THREADS:-6}
echo "chain2 done $(date '+%F %T')"
