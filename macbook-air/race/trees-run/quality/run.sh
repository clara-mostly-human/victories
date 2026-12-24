T=$HOME/Projects/victris/race; cd $T/trees-run/quality; export COMPARE_MODELS=$T/trees-kit/models COMPARE_STEP=5
for m in columns-21 pillars-21; do
$T/trees-build/field-marshal/target/release/examples/compare look $T/trees-kit/nets $m $T/trees-kit/games-$m.txt 2 24 g330000f512 g330000f512t8 g330000k2w1024f512t8 g900000f512 g900000f512t8 > $m.txt 2> $m.err
echo "$(date +%H:%M:%S) $m exit $? $(grep -c ^SAID $m.txt)"
done
