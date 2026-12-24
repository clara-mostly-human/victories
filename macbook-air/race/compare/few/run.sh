C=$HOME/Projects/victris/race/compare; cd $C/few
export COMPARE_MODELS=$C/shared/engine/ane-c220-p200 COMPARE_STEP=5
for m in columns-21 pillars-21; do for f in 0 512; do
GPUSEARCH_FEW=$f $C/src/field-marshal/target/release/examples/compare look $C/shared/compare/iso $m $C/shared/compare/games-$m.txt 2 24 g330000 g900000 > $m-$f.txt 2> $m-$f.err
echo "$(date +%H:%M:%S) $m $f exit $? $(grep -c ^SAID $m-$f.txt)"
done; done; echo END
