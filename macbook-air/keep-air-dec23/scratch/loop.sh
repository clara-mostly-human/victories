#!/bin/zsh
# loop.sh TAG TIMES: the last-tick test again and again
S=/private/tmp/claude-502/s/621602841417/scratchpad
cd /Users/me/Projects/victris/air-gpu/field-marshal/crates/bot
for i in $(seq $2); do ONLY_LAST=1 $S/marshal-test mill --nocapture > $S/loop-$1-$i.out 2>&1; done
echo done > $S/loop-$1.end
