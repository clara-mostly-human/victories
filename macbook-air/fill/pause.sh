#!/bin/zsh
# pause.sh: freeze the running fill (SIGSTOP), nothing is lost; resume.sh continues it.
for p in $(pgrep -f 'fill/grow3-|solver-check-.*/audit '); do kill -STOP $p && echo "paused $p"; done
date '+%T paused' >> /Users/me/Projects/victris/fill/pauses.log
