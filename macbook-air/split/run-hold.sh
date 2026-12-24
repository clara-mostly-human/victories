#!/bin/zsh
# answers of the Neural Engine in earlier: PART WAYS, then HOLD:EARLY pairs; each a program of its own, with the GPU alone in each
cd /Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; o=out/hold; mkdir -p $o; export ANE=$PWD/models/ane; part=$1; ways=$2; shift 2
for h in $@; do
  while true; do [ -e ../race/gpu-long-run ] || { setopt noclobber; { echo "split thread, cores and GPU (live search, answers of the Neural Engine in earlier), until about $(date -v+${SECS:-45}S +%T)" > gpu-in-use } 2>/dev/null && break }; sleep 0.5; done; unsetopt noclobber
  GPUSEARCH_HOLD=${h%:*} GPUSEARCH_EARLY=${h#*:} perl -e 'alarm 58; exec @ARGV' ${TOOL:-metal-check/wavespeed-g199} $N 450 60 1500000 ${MOVES:-3} $ways > $o/$part-${h/:/-}.txt 2> $o/$part-${h/:/-}.err
  echo "ended $? $(date +%T)" >> $o/$part-${h/:/-}.txt; mv gpu-in-use out/gpu-in-use.last; sleep 1.5
done
echo "done $(date +%T)" > $o/$part.done
