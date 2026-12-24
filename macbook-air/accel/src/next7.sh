#!/bin/zsh
# next7.sh: 1024x512 grown out of the best 512x256 nets, on the corrected lessons alone
cd /Users/me/Projects/victris/accel; while pgrep -f src/next6.sh > /dev/null; do sleep 1; done
source <(sed -n '/^cd /p;/^export/p;/^t()/p;/^C=/p' src/next2.sh)
LR=0.0005 K=30000 t wide pil data/wide/pil-start.json $P/sp4 $XP $P/sp4
LR=0.0005 K=30000 t wide col data/wide/col-start.json $C/sp4 $XC $C/sp4
date +%T
