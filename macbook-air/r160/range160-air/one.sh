#!/bin/sh
# one.sh SECONDS MAX_MB OUT "r-d3/REPLAY.jsonl TICK"
S=$1; MB=$2; OUT=$3; M=$4; g=$(basename "${M% *}" .jsonl); t=${M##* }; f=one-$g-$t
[ -e stop ] && exit 0
grep "\"g\":\"$g\"" "$OUT" | grep -q "\"t\":$t," && exit 0
echo "$PWD/games/$M" > "$f.mom"
./rangeat --moments "$f.mom" --k 7 --budget "$S" --threads 1 --ceiling 0 > "$f.out" 2> "$f.err" & p=$!; top=0
while kill -0 $p 2>/dev/null; do
    r=$(ps -o rss= -p $p | tr -d ' '); [ "${r:-0}" -gt $top ] && top=$r
    if [ -e stop ] || [ "${r:-0}" -gt $((MB * 1024)) ]; then kill -9 $p; echo "ended at $r kB: $M" >> ended.log; break; fi
    sleep 1
done
wait $p 2>/dev/null; echo "$top $M" >> peak-kB.log
[ -s "$f.out" ] && { cat "$f.out" >> "$OUT"; rm -f "$f.err"; }
rm -f "$f.mom" "$f.out"
