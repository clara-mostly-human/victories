#!/bin/zsh
# build-kept.sh BIN: examples/kept without the slow whole-program step, copied to BIN
cd /Users/me/Projects/victris/split/live/field-marshal; export PATH=$HOME/.cargo/bin:$PATH; O=../../out/kept/build.txt
CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8 cargo build --release --offline -p victris-engine --examples --target-dir ../../target-kept > $O 2>&1; R=$?; [ $R = 0 ] && cp ../../target-kept/release/examples/kept ../../$1; echo rc $R >> $O
