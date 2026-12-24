#!/bin/sh
# Pushes every pillars-d net as soon as it is trained (n1, n2, ...) as
# field-marshal/data-nets/scratch-b/pillars-21-pd<g>.json to claude/project-thread-p5v4la, only
# that file, with its v K at 3,200 in the message where already scored. Log: pushd.log. Stops on STOPPUSH.
C=/Volumes/Projects/victris/data/az/scratch-pd; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
g=1
while [ ! -e $C/STOPPUSH ]; do
  if [ -s $C/pillars-d/n$g.json ] && [ -s $C/pillars-d/d$g/pillars-21.json ]; then
    cd $W || exit 1
    if [ ! -e $D/pillars-21-pd$g.json ]; then
      cp $C/pillars-d/n$g.json $D/pillars-21-pd$g.json && git add $D/pillars-21-pd$g.json
      git commit -q -m "scratch-pd pillars-21-pd$g (12,800-line lessons)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
      for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
      echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): pillars-21-pd$g" >> $C/pushd.log
    fi
    g=$((g+1))
  else
    sleep 60
  fi
done
