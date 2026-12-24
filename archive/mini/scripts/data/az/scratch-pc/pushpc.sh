#!/bin/sh
# Each time vkpc.sh scores a pillars-c net (a new line in pillars-c/vk.txt), push that net as
# field-marshal/data-nets/scratch-b/pillars-21-pc<g>.json to claude/project-thread-p5v4la, only
# that file. One line a push in pushc.log. Stops on STOPPUSH. With an argument, pushes that
# generation once first.
C=/Volumes/Projects/victris/data/az/scratch-pc; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
push() {
  g=$1; [ -s $C/pillars-c/n$g.json ] || return
  cd $W || return
  [ -e $D/pillars-21-pc$g.json ] && return
  vk=$(grep "^n$g v K" $C/pillars-c/vk.txt | sed 's/.*A scores \([0-9.]*\)%.*/\1/')
  cp $C/pillars-c/n$g.json $D/pillars-21-pc$g.json && git add $D/pillars-21-pc$g.json
  git commit -q -m "scratch-pc pillars-21-pc$g (v K at 3,200 lines ${vk}%)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
  for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
  echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): pillars-21-pc$g (v K ${vk}%)" >> $C/pushc.log
}
[ -n "$1" ] && push $1
n=$(wc -l < $C/pillars-c/vk.txt)
while [ ! -e $C/STOPPUSH ]; do
  sleep 60
  m=$(wc -l < $C/pillars-c/vk.txt)
  if [ $m -gt $n ]; then
    g=$(tail -1 $C/pillars-c/vk.txt | sed 's/^n\([0-9]*\) v K.*/\1/')
    push $g; n=$m
  fi
done
