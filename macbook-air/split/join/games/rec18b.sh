#!/bin/zsh
# rec18b.sh FIRST LAST: as rec18.sh, but gives way by pausing its own program (kill -STOP), so that no game is done twice. The turn that was being
# searched at a pause is spoilt: its line number goes to hr-N.skip and is left out.
cd /Users/me/Projects/victris/split/join/games
source ./theirs.sh
mark=/Users/me/Projects/victris/split/gpu-in-use
for n in {$1..$2}; do
  [[ -s hr-$n.jsonl ]] && continue
  [[ -e rec-stop ]] && exit 0
  g=$(sed -n ${n}p hs.list); part=hr-$n.b
  while theirs || [[ -e $mark ]]; do sleep 1; done
  echo "hidden turns of ladder games, split/join, until $(date -v+4M +%H:%M)" > $mark
  nice -n 5 ./hiddenset-s record st18t.json $part $g 2>> hr.log &
  p=$!; paused=0
  while kill -0 $p 2>/dev/null; do
    if theirs; then
      [[ $paused = 0 ]] && { kill -STOP $p; paused=1; mv $mark $mark.join-last; echo "$n paused $(date +%T)" >> hr.list; }
    elif [[ $paused = 1 && ! -e $mark ]]; then
      echo $(( $(wc -l < $part) + 1 )) >> hr-$n.skip; echo "hidden turns of ladder games, split/join, until $(date -v+4M +%H:%M)" > $mark
      kill -CONT $p; paused=0; echo "$n on $(date +%T)" >> hr.list
    fi
    sleep 0.5
  done
  [[ -e $mark ]] && mv $mark $mark.join-last
  touch hr-$n.skip
  awk 'NR==FNR{s[$1]=1;next} !(FNR in s)' hr-$n.skip $part > hr-$n.c 
  [[ -s hr-$n.skip ]] || cp $part hr-$n.c
  mv hr-$n.c hr-$n.jsonl; echo "$n $(wc -l < hr-$n.jsonl) turns $(date +%T)" >> hr.list
done
echo done >> hr.list
