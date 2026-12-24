# first moves at equal lines, main against waiting, on the 48 positions with searches of 1,600,000 lines (equal/); one way a program
T=$HOME/Projects/victris/race; mkdir -p $T/waiting/moves; cd $T/waiting/moves; export COMPARE_MODELS=$T/trees-kit/models COMPARE_STEP=5
for part in ${PARTS:-26 32 38 44}; do for m in columns-21 pillars-21; do for v in main waiting; do for w in ${WAYS:-g850000f512t8}; do
o=$v-$m-$part-$w.txt; [ -s $o ] && [ $(grep -c ^SAID $o) = 6 ] && continue
$T/waiting/slow-$v/field-marshal/target/release/examples/compare look $T/trees-kit/nets $m $T/trees-kit/games-$m.txt $part 6 $w > $o 2> $o.err; echo "$(date +%T) $v $m $part $w: $(grep -c ^SAID $o) of 6"
done; done; done; done
