#!/bin/zsh
# build-walk.sh BIN: src/walk.rs on what is checked out in live/, copied to BIN
cd /Users/me/Projects/victris/split/live/field-marshal; export PATH=$HOME/.cargo/bin:$PATH; O=../../out/walk-build.txt
mkdir -p crates/engine/examples; cp ../../src/walk.rs crates/engine/examples/walk.rs
CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8 cargo build --release --offline -p victris-engine --example walk --target-dir ../../target-kept > $O 2>&1; R=$?
[ $R = 0 ] && { rm -f ../../$1; cp ../../target-kept/release/examples/walk ../../$1; }; rm crates/engine/examples/walk.rs; rmdir crates/engine/examples 2>/dev/null; grep -E "^(error|warning)|-->" -A7 $O | head -40; echo rc $R
