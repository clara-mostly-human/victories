#!/bin/zsh
# rec18.sh FIRST LAST: v18 with the solver goes through ladder games FIRST to LAST of hs.list, hidden turns to hr-N.jsonl. "Use the Air's whole
# chip" has first call on the GPU: a game starts only when nothing of it runs, and is broken off and done again when something starts.
cd /Users/me/Projects/victris/split/join/games
mark=/Users/me/Projects/victris/split/gpu-in-use; long=/Users/me/Projects/victris/race/gpu-long-run
theirs() { [[ -e $long ]] || pgrep -f "projects/victris/movement/|/movegpu|mvmap.sh|race/quiet.sh|Projects/victris/movement/" > /dev/null }
for n in {$1..$2}; do
  [[ -s hr-$n.jsonl ]] && continue
  g=$(sed -n ${n}p hs.list); k=0
  while true; do
    [[ -e rec-stop ]] && exit 0
    while theirs || [[ -e $mark ]]; do sleep 3; done
    k=$((k+1)); part=hr-$n.part$k
    echo "hidden turns of ladder games, split/join, until $(date -v+4M +%H:%M)" > $mark
    nice -n 5 ./hiddenset-s record st18t.json $part $g 2>> hr.log &
    p=$!; broken=0
    while kill -0 $p 2>/dev/null; do if theirs; then kill $p; broken=1; fi; sleep 1; done
    mv $mark $mark.join-last
    [[ $broken = 0 ]] && { mv $part hr-$n.jsonl; echo "$n $(wc -l < hr-$n.jsonl) turns $(date +%T)" >> hr.list; break; }
    echo "$n gave way $(date +%T)" >> hr.list
  done
done
echo done >> hr.list
