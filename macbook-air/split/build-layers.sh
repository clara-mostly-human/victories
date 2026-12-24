#!/bin/zsh
# build-layers.sh: the timing of the first two layers, to bin-layers
cd /Users/me/Projects/victris/split/gpu-new/repo/field-marshal; export PATH=$HOME/.cargo/bin:$PATH; S=/Users/me/Projects/victris/split
rm -f $S/bin-layers $S/target-new/release/examples/layers; CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8 cargo build --release --offline -p victris-gpusearch --example layers --target-dir $S/target-new 2>&1 | grep -E "^(error|warning)|Finished" -A8 | head -40
cp $S/target-new/release/examples/layers $S/bin-layers
