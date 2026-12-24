#!/bin/zsh
setopt NO_BG_NICE
F=/Users/me/Projects/victris/fill
$F/costly5.sh columns columns.txt costly/columns.txt columns5.store costly-columns5 ${THREADS:-6}
$F/costly5.sh arena arena-oldest-first.txt costly/arena.txt arena5.store costly-arena5 ${THREADS:-6}
$F/fill5.sh columns.txt ${THREADS:-6}
