#!/bin/sh
# W-L-D for A from the replays in a folder: winner k is bots[k-1] (seats swap within a pair), null a draw
cd $1; w=0; l=0; d=0
for f in *.jsonl; do
  seats=$(head -1 $f | grep -o '"bots":\[[^]]*\]' | grep -o '"name":"[AB]"' | tr -d '"' | sed 's/name://' | tr -d '\n')
  win=$(tail -1 $f | grep -o '"winner":[^,}]*' | cut -d: -f2)
  case $win in null) d=$((d+1));; 1) [ "${seats%?}" = A ] && w=$((w+1)) || l=$((l+1));; 2) [ "${seats#?}" = A ] && w=$((w+1)) || l=$((l+1));; esac
done
echo "A $w - B $l - draws $d of $((w+l+d)) games"
