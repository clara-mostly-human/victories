#!/bin/zsh
# all.sh [BIN]: columns, then pillars, then the open map oldest first, one store.
F=/Users/me/Projects/victris/fill
$F/fill.sh columns columns.txt 10 $1
$F/fill.sh pillars pillars.txt 10 $1
$F/fill.sh arena arena-oldest-first.txt 10 $1
