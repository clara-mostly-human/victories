#!/bin/zsh
# meet.sh: costly/columns lines 1..2129 on 272c94643 (cloud does 2130..4600), then every line of 1..2129 that hit 60 s, again
setopt NO_BG_NICE
F=/Users/me/Projects/victris/fill; export BIN=$F/grow3-272c94643; C=$F/columns
J=($C/costly-columns5.part1.jsonl $C/costly-columns5.jsonl $C/costly-columns5-272c.jsonl)
python3 $F/tools/costly_lists.py $C/costly/columns.txt 2129 rest $C/costly/columns-rest2.txt $J
$F/costly5b.sh columns columns.txt costly/columns-rest2.txt columns5.store costly-columns5-272c-b ${THREADS:-6}
python3 $F/tools/costly_lists.py $C/costly/columns.txt 2129 stopped $C/costly/columns-stopped.txt $J $C/costly-columns5-272c-b.jsonl
$F/costly5b.sh columns columns.txt costly/columns-stopped.txt columns5.store costly-columns5-272c-again ${THREADS:-6}
echo "meet.sh done $(date '+%F %T')"
