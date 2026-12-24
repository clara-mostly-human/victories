#!/bin/zsh
S=/Users/me/Projects/victris/split
$S/build-quick.sh bin-quick > $S/out/quick-build.txt 2>&1
cd $S/gpu-new/repo/field-marshal; export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8
GPUSEARCH_NETS=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4 cargo test --release --offline -p victris-gpusearch --target-dir $S/target-new --test metal -- --nocapture 2>&1 | grep -vE "^ *(Compiling|Finished|Running)" > $S/out/quick-metal-big.txt
echo DONE >> $S/out/quick-metal-big.txt
