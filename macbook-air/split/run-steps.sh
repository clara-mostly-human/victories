#!/bin/zsh
# the steps table of waves-04a at 4,096 and 8,192, three maps, before anything else of mine
cd /Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; mkdir -p out/steps04a
while true; do [ -e ../race/gpu-long-run ] || { setopt noclobber; { echo "split thread (live search, steps table), until about $(date -v+40S +%T)" > gpu-in-use } 2>/dev/null && break }; sleep 0.2; done; unsetopt noclobber
date +%T > out/steps04a/time
for r in 1 2; do for w in 4096 8192; do WAVES_ONLY=steps perl -e 'alarm 25; exec @ARGV' metal-check/waves-04a $N 450 60 21 $w > out/steps04a/$w-$r.txt 2>&1; echo "ended $? $(date +%T)" >> out/steps04a/$w-$r.txt; done; done
mv gpu-in-use out/gpu-in-use.last
