#!/bin/sh
# pusheach.sh RUNDIR NAME PREFIX FROM [TO]: push every generation's net RUNDIR/NAME/n<g>.json as it is
# made, from g=FROM, as field-marshal/data-nets/scratch-b/arena-21-PREFIX<g>.json (unscored) to
# claude/project-thread-p5v4la. Log RUNDIR/pushc.log. Stops on RUNDIR/STOPEACH or after TO.
C=$1; R=$2; X=$3; g=$4; TO=${5:-999}; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
while [ ! -e $C/STOPEACH ] && [ $g -le $TO ]; do
  if [ -s $C/$R/n$g.json ]; then
    sleep 5
    if [ ! -e $W/$D/arena-21-$X$g.json ]; then
      cp $C/$R/n$g.json $W/$D/arena-21-$X$g.json
      ( cd $W && git add $D/arena-21-$X$g.json && git commit -q -m "$(basename $C) arena-21-$X$g (pushed as made, unscored)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
        echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): arena-21-$X$g (as made, unscored)" >> $C/pushc.log )
    fi
    g=$((g+1))
  else
    sleep 60
  fi
done
