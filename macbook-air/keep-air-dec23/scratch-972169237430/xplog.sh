#!/bin/zsh
/usr/bin/log show --last 60m --style compact --predicate '(process == "syspolicyd" OR process BEGINSWITH "XProtect" OR process == "CoreServicesUIAgent") AND (eventMessage CONTAINS[c] "malware" OR eventMessage CONTAINS[c] "cores-speed" OR eventMessage CONTAINS[c] "trash" OR eventMessage CONTAINS[c] "/before" OR eventMessage CONTAINS[c] "/now")' > /private/tmp/claude-502/s/972169237430/scratchpad/xp.txt 2>&1
echo done >> /private/tmp/claude-502/s/972169237430/scratchpad/xp.txt
