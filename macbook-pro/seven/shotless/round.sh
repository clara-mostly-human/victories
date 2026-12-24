#!/bin/bash
# round.sh SECONDS SCORE: waits so long (or until the match of SCORE has ended), then prints its score, packs the answers for an upload, and shows load and memory
S=/Users/me/Projects/victris/scratch; T=$(( $(date +%s) + $1 )); W=0; pgrep -x netmatch-3 > /dev/null && W=1
until [ $(date +%s) -gt $T ]; do sleep 5; [ $W = 1 ] && ! pgrep -x netmatch-3 > /dev/null && { echo "match ended"; break; }; done
H=$(date +%H%M); date +%T; python3 -I $S/netmatch/score.py $S/netmatch/$2 | cut -c1-150; $S/seven/shotless/pack.sh | head -1
python3 -I $S/netmatch/counts.py $S/netmatch/$2; python3 -I $S/netmatch/lines.py $S/netmatch/$2 | tail -1; wc -l $S/seven/shotless/slow/answers.jsonl $S/seven/shotless/fast/answers.jsonl | head -2
gzip -c $S/seven/shotless/m1max-shotless-answers.jsonl > $S/seven/shotless/sent/m1max-shotless-answers-$H.jsonl.gz; ls -la $S/seven/shotless/sent/m1max-shotless-answers-$H.jsonl.gz | awk '{print $5,$9}'
memory_pressure -Q | tail -1; pgrep -x grow3 | wc -l; $S/load/cores 8
