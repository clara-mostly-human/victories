#!/bin/zsh
# one158.sh: once the 12 games are recorded: spy-master's ladder game of tick 158 through v18 with the solver, three times, giving way as rec18b.sh does
cd /Users/me/Projects/victris/split/join/games; source ./theirs.sh; mark=/Users/me/Projects/victris/split/gpu-in-use
while ! grep -q done hr.list; do [[ -e rec-stop ]] && exit 0; sleep 2; done
for k in 1 2 3; do
  while theirs || [[ -e $mark ]]; do sleep 1; done
  nice -n 5 ./hiddenset-u record st18t.json h158-$k.jsonl live158.jsonl 2>> hr.log & p=$!; paused=0
  while kill -0 $p 2>/dev/null; do
    if theirs; then [[ $paused = 0 ]] && { kill -STOP $p; paused=1; echo "158-$k paused $(date +%T)" >> h158.list; }
    elif [[ $paused = 1 ]]; then kill -CONT $p; paused=0; echo "158-$k on, line $(wc -l < h158-$k.jsonl) $(date +%T)" >> h158.list; fi; sleep 0.5
  done
  echo "158-$k $(wc -l < h158-$k.jsonl) $(date +%T)" >> h158.list
done
echo done >> h158.list
