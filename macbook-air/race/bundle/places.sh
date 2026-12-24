# the 48 places at 450 ms a tick, with and without the patch, as they are and with the fighters changed over; goes on where it was
T=$HOME/Projects/victris/race; mkdir -p $T/waiting/places; cd $T/waiting/places; export COMPARE_MODELS=$T/trees-kit/models COMPARE_STEP=5
w=g@450f512t8
for part in 26 32 38 44; do for m in columns-21 pillars-21; do for s in as swap; do for v in ended plain; do
o=$v-$s-$m-$part.txt; [ -s $o ] && [ $(grep -c ^SAID $o) = 6 ] && continue
if [ $s = swap ]; then export COMPARE_SWAP=1; else unset COMPARE_SWAP; fi
$T/bundle/$v/field-marshal/target/release/examples/compare2 look $T/trees-kit/nets $m $T/trees-kit/games-$m.txt $part 6 $w > $o 2> $o.err; echo "$(date +%T) $v $s $m $part: $(grep -c ^SAID $o) of 6"
done; done; done; done
echo ALL
