# the lean on the slow positions: both ways round, today's search and the waiting one, 250 ms; then the waiting one on the 48 positions, both ways round
T=$HOME/Projects/victris/race; cd $T/waiting; N=../trees-build/data/scout-nets/isolation-c220-p200-a70; P=../slow/pack; mkdir -p lean
for v in main waiting; do for s in "" 1; do
X=slow-$v/field-marshal/target/release/examples/slowswap; [ -n "$s" ] && export SLOW_SWAP=1 || unset SLOW_SWAP
SLOW_MAP=columns-21 $X $N $P/g6379860_7b332c1e.jsonl 0 479,484,489,491,494,495,496,501,505,508 250 f512t8 > lean/$v-columns-swap$s.txt 2>> slow.err
SLOW_MAP=arena-21 $X $N $P/g6379464_d473c3c6.jsonl 1 93,168,169,170,171,172,175,176 250 f512t8 > lean/$v-open-swap$s.txt 2>> slow.err; echo "$(date +%T) $v swap=$s exit $?"
done; done
unset SLOW_SWAP; export COMPARE_MODELS=$T/trees-kit/models COMPARE_STEP=5
for part in 26 32 38 44; do for m in columns-21 pillars-21; do for s in "" 1; do [ -n "$s" ] && export COMPARE_SWAP=1 || unset COMPARE_SWAP
slow-waiting/field-marshal/target/release/examples/compareswap look $T/trees-kit/nets $m $T/trees-kit/games-$m.txt $part 6 g850000f512t8 > lean/w48-$m-$part-swap$s.txt 2>> slow.err; echo "$(date +%T) $m $part swap=$s $(grep -c ^SAID lean/w48-$m-$part-swap$s.txt) of 6"
done; done; done
