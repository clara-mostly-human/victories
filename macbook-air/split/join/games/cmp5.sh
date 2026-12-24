cd /Users/me/Projects/victris/split/join/games/same
for m in arena-21 columns-21 pillars-21; do for g in 0000 0001; do
  a=(base/*-$g-$m-41.jsonl(N)); b=(new/*-$g-$m-41.jsonl(N))
  [[ -n "$a" && -n "$b" ]] && { cmp -s $a $b && echo "$m $g the same, $(wc -l < $a) lines" || echo "$m $g DIFFERENT"; }
done; done
