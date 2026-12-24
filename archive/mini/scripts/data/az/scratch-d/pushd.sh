#!/bin/sh
# Pushes every columns-d net as soon as it is trained (n1, n2, ...) as
# field-marshal/data-nets/scratch-b/columns-21-d<g>.json to claude/project-thread-p5v4la, only
# that file, with its v K at 3,200 in the message where already scored. Log: pushd.log. Stops on STOPPUSH.
C=/Volumes/Projects/victris/data/az/scratch-d; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
g=1
while [ ! -e $C/STOPPUSH ]; do
  if [ -s $C/columns-d/n$g.json ] && [ -s $C/columns-d/d$g/columns-21.json ]; then
    cd $W || exit 1
    if [ ! -e $D/columns-21-d$g.json ]; then
      cp $C/columns-d/n$g.json $D/columns-21-d$g.json && git add $D/columns-21-d$g.json
      git commit -q -m "scratch-d columns-21-d$g (12,800-line lessons)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
      for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
      echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): columns-21-d$g" >> $C/pushd.log
    fi
    g=$((g+1))
  else
    sleep 60
  fi
done
