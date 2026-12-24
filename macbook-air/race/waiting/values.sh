# the same lines instead of the same time: main with 375 and 500 ms, waiting with 250 (there already) and 170
cd ~/Projects/victris/race/waiting; N=../trees-build/data/scout-nets/isolation-c220-p200-a70; T=../slow/pack
for w in "main 375" "waiting 170" "main 500"; do set -- $w; X=$PWD/slow-$1/field-marshal/target/release/examples/slow
SLOW_MAP=columns-21 $X $N $T/g6379860_7b332c1e.jsonl 0 484,494,495,496,501,505,508 $2 f512t8 Lf0 > values-$1-$2-columns.txt 2>> slow.err
SLOW_MAP=arena-21 $X $N $T/g6379464_d473c3c6.jsonl 1 168,172,175,176 $2 f512t8 Lf0 > values-$1-$2-open.txt 2>> slow.err; echo "$(date +%T) $w: exit $?"
done
