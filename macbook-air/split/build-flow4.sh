#!/bin/zsh
# build-flow4.sh BIN [FOLDER]: src/flowwalk4.rs on flow4/ as it is, copied to BIN
cd /Users/me/Projects/victris/split/${2:-flow4}/metal; export PATH=$HOME/.cargo/bin:$PATH; O=../../out/flow-build.txt
cp ../../src/flowwalk4.rs examples/flowwalk.rs; CARGO_PROFILE_RELEASE_LTO=off cargo build --release --offline --example flowwalk --target-dir ../../target-flow4 > $O 2>&1; R=$?
[ $R = 0 ] && { rm -f ../../$1; cp ../../target-flow4/release/examples/flowwalk ../../$1; }; grep -E "^(error|warning)|-->" -A7 $O | head -40; echo rc $R
