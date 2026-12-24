#!/bin/zsh
# build-flow.sh BIN: src/flowwalk.rs on flow/ as it is, copied to BIN
cd /Users/me/Projects/victris/split/flow/metal; export PATH=$HOME/.cargo/bin:$PATH; O=../../out/flow-build.txt
cp ../../src/flowwalk.rs examples/; CARGO_PROFILE_RELEASE_LTO=off cargo build --release --offline --example flowwalk --target-dir ../../target-flow > $O 2>&1; R=$?
[ $R = 0 ] && { rm -f ../../$1; cp ../../target-flow/release/examples/flowwalk ../../$1; }; grep -E "^(error|warning)|-->" -A7 $O | head -40; echo rc $R
