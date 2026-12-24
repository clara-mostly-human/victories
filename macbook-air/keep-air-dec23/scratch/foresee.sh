cd ~/Projects/victris/movement/field-marshal
for q in "kit11/games B" "ours field-marshal" "ours foot-soldier" "sb songbird" "sb-odd songbird"; do
 g=${q% *}; n=${q#* }; d=/Users/me/Projects/victris/movement-data/$g; [ $g = ours ] && d=~/Projects/victris/split/join/corpus/sb-ours; [ $g = sb ] && d=~/Projects/victris/split/join/corpus/sb; [ $g = sb-odd ] && continue
 for h in songbird field-marshal foot-soldier others; do f=/Users/me/Projects/victris/movement-data/still/columns-$h-dec23.json; [ $h = others ] && f=/Users/me/Projects/victris/movement-data/still/columns-others-1675.json
 echo "== games $g, the moves of $n, by the odds of $h"; target/release/onepass columns-21 /Users/me/Projects/victris/movement-data/setups/columns-5hp.pack $f --weights "weapons, now" --foresee $d --them $n; done; done
echo over
