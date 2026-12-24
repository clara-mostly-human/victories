#!/bin/bash
# the match stands still while everything in between/ runs alone on the GPU, then goes on
cd /Users/me/Projects/victris/scratch/match; m=$(pgrep -x matchgpu | head -1); say() { echo "$(date +%T) $*"; }
kill -STOP $m; trap 'kill -CONT $m' EXIT; sleep 2; say "match $m stands still"
for f in between/*.sh; do if [ -f "$f" ]; then say "between: $f"; bash "$f"; say "ENDED $f, code $?"; mv "$f" done/; fi; done
say "ALL ENDED, the match goes on"
