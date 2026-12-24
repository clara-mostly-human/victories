#!/bin/zsh
# next4.sh: 1024x512 on the corrected lessons alone, and a slower rate for 512x256
cd /Users/me/Projects/victris/accel; while pgrep -f src/next3.sh > /dev/null; do sleep 1; done
source <(sed -n '/^cd /p;/^export/p;/^t()/p;/^C=/p' src/next2.sh)
t mix-col big-new data/size/big-60k.json $C/sp4 $XC $C/sp4
LR=0.0005 t mix-col new-slow data/size/long-1e3.json $C/sp4 $XC $C/sp4
K=10000 t mix-col new-10k data/size/long-1e3.json $C/sp4 $XC $C/sp4
date +%T
