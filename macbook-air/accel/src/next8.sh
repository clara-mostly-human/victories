#!/bin/zsh
# next8.sh: columns: networks with different pasts, each taught the corrected lessons alone, to be averaged into one wider network
cd /Users/me/Projects/victris/accel; while pgrep -f src/next7.sh > /dev/null; do sleep 1; done
source <(sed -n '/^cd /p;/^export/p;/^t()/p;/^C=/p' src/next2.sh); export LR=0.0004
t merge s512 data/arch/512x256.json $C/sp4 $XC $C/sp4
t merge s1024x256 data/arch/1024x256.json $C/sp4 $XC $C/sp4
t merge s1024x128 data/arch/1024x128.json $C/sp4 $XC $C/sp4
date +%T
