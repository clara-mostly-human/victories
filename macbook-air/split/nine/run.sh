#!/bin/zsh
# nine/run.sh OUT SECONDS THREADS MODEL...: under the marker, so that nobody's timing is disturbed
cd /Users/me/Projects/victris/split; o=$1; shift
while true; do [ -e ../race/gpu-long-run ] || { setopt noclobber; { echo "split thread, cores and GPU (Neural Engine models), until about $(date -v+15S +%T)" > gpu-in-use } 2>/dev/null && break }; sleep 0.1; done; unsetopt noclobber
date +%T > $o; perl -e 'alarm 30; exec @ARGV' nine/ninespeed $@ >> $o 2>&1; mv gpu-in-use out/gpu-in-use.last
