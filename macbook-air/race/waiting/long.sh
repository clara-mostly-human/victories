# do the values of the waiting search come from its extra lines? today's search with 375 and 1,000 ms, the waiting one with 1,000
cd ~/Projects/victris/race/waiting; N=../trees-build/data/scout-nets/isolation-c220-p200-a70; P=../slow/pack
for w in "main 800" "waiting 800"; do set -- $w; X=slow-$1/field-marshal/target/release/examples/slowswap
SLOW_MAP=columns-21 $X $N $P/g6379860_7b332c1e.jsonl 0 494,495,496,508 $2 f512t8 > lean/$1-columns-$2.txt 2>> slow.err
SLOW_MAP=arena-21 $X $N $P/g6379464_d473c3c6.jsonl 1 170,171,172,176 $2 f512t8 > lean/$1-open-$2.txt 2>> slow.err; echo "$(date +%T) $w exit $?"
done
