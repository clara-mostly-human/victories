#!/bin/zsh
# build-qual.sh BIN: qual/kept.rs (what a decision loses, over whole games) on what is checked out in live/
cd /Users/me/Projects/victris/split/live/field-marshal; export PATH=$HOME/.cargo/bin:$PATH; O=../../out/qual-build.txt
mkdir -p crates/engine/examples; cp ../../qual/kept.rs crates/engine/examples/kept.rs
CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8 cargo build --release --offline -p victris-engine --example kept --target-dir ../../target-kept > $O 2>&1; R=$?
[ $R = 0 ] && { rm -f ../../$1; cp ../../target-kept/release/examples/kept ../../$1; }; rm crates/engine/examples/kept.rs; rmdir crates/engine/examples 2>/dev/null; grep -E "^(error|warning)" -A7 $O | head -30; echo rc $R
