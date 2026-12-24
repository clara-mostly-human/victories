#!/bin/zsh
# as run-hold.sh, but once the marker is up it waits (60 s at most) until nobody counts on the fast cores: PART WAYS
cd /Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; o=out/hold; mkdir -p $o; export ANE=$PWD/models/ane; part=$1; ways=$2
while true; do [ -e ../race/gpu-long-run ] || { setopt noclobber; { echo "split thread, cores and GPU (live search, Neural Engine beside the GPU), until about $(date -v+${SECS:-50}S +%T)" > gpu-in-use } 2>/dev/null && break }; sleep 0.2; done; unsetopt noclobber
for i in {1..120}; do pgrep -f "bin/fed/|rustc" > /dev/null || break; sleep 0.5; done
echo "began $(date +%T) after $i looks; others: $(ps axo pcpu,ni,comm -r | sed -n 2,6p | awk '$1>20' | tr '\n' ';' | tr -s ' ')" > $o/$part.txt
perl -e 'alarm 58; exec @ARGV' ${TOOL:-metal-check/wavespeed-l04} $N 450 60 1500000 ${MOVES:-3} $ways >> $o/$part.txt 2> $o/$part.err
echo "ended $? $(date +%T)" >> $o/$part.txt; mv gpu-in-use out/gpu-in-use.last
