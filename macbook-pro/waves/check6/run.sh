#!/bin/bash
S=/Users/me/Projects/victris/scratch; cd $S/waves/check6; . $S/env.sh
export NETS=$S/live/nets MODELS=$S/live/ane-air
sh mini-check-6.sh /Users/me/Projects/victris/repo build || { echo "build failed" > done; exit; }
$S/seven/pause.sh > /dev/null; sleep 2
sh mini-check-6.sh /Users/me/Projects/victris/repo holds > holds.out 2>&1; echo holds >> done
sh mini-check-6.sh /Users/me/Projects/victris/repo ways > ways.out 2>&1; echo ways >> done
[ -e $S/seven/hold ] || $S/seven/go.sh > /dev/null
