#!/bin/zsh
# resume.sh: continue what pause.sh froze. Pids in keep-frozen.pids (fills frozen on purpose) stay frozen.
K=/Users/me/Projects/victris/fill/keep-frozen.pids
for p in $(pgrep -f 'fill/grow3-|solver-check-.*/audit '); do
  grep -qx "$p" $K 2>/dev/null && { echo "kept frozen $p"; continue; }
  kill -CONT $p && echo "resumed $p"
done
date '+%T resumed' >> /Users/me/Projects/victris/fill/pauses.log
