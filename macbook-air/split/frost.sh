#!/bin/zsh
# frost.sh PID: when that has ended: the metal test of 766477e88, then speed of f7717c3da and 766477e88 by turns, two rounds, and once more the other way round
S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split; cd $R; N=$S/kit4/x/gpu-search-kit4
while kill -0 $1 2>/dev/null; do sleep 2; done
until grep -q "^built" out/build-frost.txt; do sleep 2; done
b=$(ls -t $S/at-7664/target/release/deps/metal-* $S/at-7664/target/release/build/victris-gpusearch/*/out/metal-* 2>/dev/null | grep -v "\.d$" | head -1)
{ echo "== metal test, $b $(date +%T)"; cd $S/at-7664/field-marshal/crates/gpusearch; perl -e 'alarm 280; exec @ARGV' $b --nocapture; echo "exit $?"; } > $R/out/frost-metal.txt 2>&1
cd $R
for v in f771 7664 7664 f771; do echo "== $v $(date +%T) load $(sysctl -n vm.loadavg)"; perl -e 'alarm 120; exec @ARGV' ./bin-speed-at-$v $N 450 100 600000 25 2k0w2048n512t8h128; done > out/frost-speed.txt 2>&1
echo done >> out/frost-speed.txt
