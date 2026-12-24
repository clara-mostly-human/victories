# equal time: 600,000 lines without groups against 850,000 with, both held against 1,600,000 lines of each kind
T=$HOME/Projects/victris/race; cd $T/trees-run/equal; export COMPARE_MODELS=$T/trees-kit/models COMPARE_STEP=5
for part in 26 32; do for m in columns-21 pillars-21; do
$T/trees-build/field-marshal/target/release/examples/compare look $T/trees-kit/nets $m $T/trees-kit/games-$m.txt $part 6 g600000f512 g850000f512t8 g1600000f512 g1600000f512t8 > $m-$part.txt 2> $m-$part.err
echo "$(date +%H:%M:%S) $m $part exit $? $(grep -c ^SAID $m-$part.txt)"
done; done
for part in 38 44; do for m in columns-21 pillars-21; do
$T/trees-build/field-marshal/target/release/examples/compare look $T/trees-kit/nets $m $T/trees-kit/games-$m.txt $part 6 g600000f512 g850000f512t8 g1600000f512 g1600000f512t8 > $m-$part.txt 2> $m-$part.err
echo "$(date +%H:%M:%S) $m $part exit $? $(grep -c ^SAID $m-$part.txt)"
done; done
