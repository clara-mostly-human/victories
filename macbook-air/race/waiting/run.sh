# slow-mac.sh's four runs, from the two exports
cd ~/Projects/victris/race/waiting; N=../trees-build/data/scout-nets/isolation-c220-p200-a70; T=../slow/pack
for name in main waiting main waiting; do X=$PWD/slow-$name/field-marshal/target/release/examples/slow
SLOW_MAP=columns-21 $X $N $T/g6379860_7b332c1e.jsonl 0 479,484,489,491,494,495,496,501,505,508 250 f512t8 Lf512 Lf0 >> slow-$name-columns.txt 2>> slow.err; echo "$(date +%T) $name columns: exit $?"
SLOW_MAP=arena-21 $X $N $T/g6379464_d473c3c6.jsonl 1 93,168,169,170,171,172,175,176 250 f512t8 Lf512 Lf0 >> slow-$name-open.txt 2>> slow.err; echo "$(date +%T) $name open map: exit $?"
done
