#!/bin/zsh
# next5.sh: slower rates on the corrected lessons alone
cd /Users/me/Projects/victris/accel; while pgrep -f src/next4.sh > /dev/null; do sleep 1; done
source <(sed -n '/^cd /p;/^export/p;/^t()/p;/^C=/p' src/next2.sh)
LR=0.0005 t mix-pil new-slow data/next-pil/plain.json $P/sp4 $XP $P/sp4
LR=0.00025 t mix-col new-slower data/size/long-1e3.json $C/sp4 $XC $C/sp4
LR=0.0003 K=40000 t mix-col new-slow-40k data/size/long-1e3.json $C/sp4 $XC $C/sp4
LR=0.0005 t mix-col big-slow data/size/big-60k.json $C/sp4 $XC $C/sp4
date +%T
