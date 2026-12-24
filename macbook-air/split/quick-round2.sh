#!/bin/zsh
# the author's newest commit and mine on top of it: builds, tests (small and big networks), then whole searches in turn with three batches out
S=/Users/me/Projects/victris/split; R=$S/gpu-new/repo; cd $R
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8
rm -f $S/bin-author-* $S/bin-quick-* $S/out/quick-*.txt $S/out/pairs-*.txt
git checkout -q author; cd field-marshal
cargo build --release --offline -p victris-gpusearch --example steps --example speed --target-dir $S/target-new 2>&1 | tail -1 > $S/out/quick-author.txt
cp $S/target-new/release/examples/steps $S/bin-author-steps; cp $S/target-new/release/examples/speed $S/bin-author-speed
cd $R; git checkout -q claude/quick-steps; cd field-marshal
$S/build-quick.sh bin-quick > $S/out/quick-build.txt 2>&1
GPUSEARCH_NETS=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 cargo test --release --offline -p victris-gpusearch --target-dir $S/target-new --test metal -- --nocapture 2>&1 | grep -E "positions as|^test|panicked|error" > $S/out/quick-metal-big.txt
echo DONE >> $S/out/quick-metal-big.txt
cd $S
for m in arena-21 columns-21 pillars-21; do for w in author quick author quick; do echo "== $m $w" >> out/quick-steps.txt; ./bin-$w-steps /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 $m 2>/dev/null >> out/quick-steps.txt; done; done
echo DONE >> out/quick-steps.txt
for i in {1..6}; do
  if (( i % 2 )); then a=(author quick); else a=(quick author); fi
  for w in $a; do ./bin-$w-speed /private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 450 100 1000000 5 3 2>/dev/null >> out/pairs-$w.txt; done
done
echo DONE > out/pairs-done.txt
