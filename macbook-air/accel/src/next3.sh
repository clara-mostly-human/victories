#!/bin/zsh
# next3.sh: the corrected lessons alone: longer, and with the score weighted four times
cd /Users/me/Projects/victris/accel; while pgrep -f src/next2.sh > /dev/null; do sleep 1; done
source <(sed -n '/^cd /p;/^export/p;/^t()/p;/^C=/p' src/next2.sh)
K=60000 t mix-col new-60k data/size/long-1e3.json $C/sp4 $XC $C/sp4
VW=4 t mix-col new-vw4 data/size/long-1e3.json $C/sp4 $XC $C/sp4
K=60000 t mix-pil new-60k data/next-pil/plain.json $P/sp4 $XP $P/sp4
VW=4 t mix-pil new-vw4 data/next-pil/plain.json $P/sp4 $XP $P/sp4
date +%T
