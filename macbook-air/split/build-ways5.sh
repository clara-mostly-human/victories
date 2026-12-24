#!/bin/zsh
# build-ways5.sh BIN: src/ways5.rs with gpunet
cd /Users/me/Projects/victris/split/live/field-marshal; export PATH=$HOME/.cargo/bin:$PATH; cp ../../src/ways5.rs crates/gpunet/examples/ways5.rs
CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8 cargo build --release --offline -p victris-gpunet --example ways5 --target-dir ../../target-kept > ../../out/ways5-build.txt 2>&1; R=$?
[ $R = 0 ] && { rm -f ../../$1; cp ../../target-kept/release/examples/ways5 ../../$1; }; rm crates/gpunet/examples/ways5.rs; grep -E "^(error|warning)" -A9 ../../out/ways5-build.txt | head -40; echo rc $R
