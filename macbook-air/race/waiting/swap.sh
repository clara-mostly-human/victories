# the live search on the 48 positions with the two fighters changed over; the unswapped answers are in trees-run/equal
T=$HOME/Projects/victris/race; cd $T/waiting/swap; export COMPARE_MODELS=$T/trees-kit/models COMPARE_STEP=5
for w in g850000f512t8 g1600000f512t8 g850000f512; do for part in 26 32 38 44; do for m in columns-21 pillars-21; do
o=$m-$part-$w.txt; $T/trees-build/field-marshal/target/release/examples/compareswap look $T/trees-kit/nets $m $T/trees-kit/games-$m.txt $part 6 $w > $o 2> $o.err; echo "$(date +%T) $m $part $w: $(grep -c ^SAID $o) of 6"
done; done; done
