#!/bin/zsh
# build-quick.sh BIN: the steps example of what is checked out, and the crate's tests; says what they give
cd /Users/me/Projects/victris/split/gpu-new/repo/field-marshal; export PATH=$HOME/.cargo/bin:$PATH; S=/Users/me/Projects/victris/split
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8
cargo build --release --offline -p victris-gpusearch --example steps --example speed --target-dir $S/target-new 2>&1 | grep -E "^(error|warning)|Finished" -A8 | head -40
cp $S/target-new/release/examples/steps $S/$1-steps; cp $S/target-new/release/examples/speed $S/$1-speed
cargo test --release --offline -p victris-gpusearch --target-dir $S/target-new 2>&1 | grep -E "^test |test result|panicked|error" 
echo DONE
