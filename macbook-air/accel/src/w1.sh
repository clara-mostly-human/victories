#!/bin/zsh
cd /Users/me/Projects/victris/accel
for g in ${=GO:-3}; do echo "goes $g $@"; MACROS=GOES=$g,FEWK=${K:-8}$X out/wave ${S:-out/rows} 10 ${C:-12} ${=T:-out/take/k6 out/take/k5} 2>&1 | grep -v "zero:\|  go\|threads"; done
