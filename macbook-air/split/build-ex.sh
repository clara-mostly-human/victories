#!/bin/zsh
# build-ex.sh FILE.rs BIN: one example on the engine that is checked out in live/
cd /Users/me/Projects/victris/split/live/field-marshal; export PATH=$HOME/.cargo/bin:$PATH; N=$(basename $1 .rs)_x; D=crates/engine/examples; mkdir -p $D; cp ../../$1 $D/$N.rs
CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8 cargo build --release --offline -p victris-engine --example $N --target-dir ../../target-kept > ../../out/ex-build.txt 2>&1; R=$?
[ $R = 0 ] && { rm -f ../../$2; cp ../../target-kept/release/examples/$N ../../$2; }; rm $D/$N.rs; rmdir $D 2>/dev/null; grep -E "^(error|warning)" -A9 ../../out/ex-build.txt | head -40; echo rc $R
