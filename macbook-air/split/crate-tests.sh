#!/bin/zsh
# crate-tests.sh: builds the crate's tests, then runs each test program by itself, all at once; one line a program
setopt NO_BG_NICE; cd /Users/me/Projects/victris/split/gpu-new/repo/field-marshal; export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8; O=/Users/me/Projects/victris/split/out
cargo test --release --offline -p victris-gpusearch --no-run --target-dir /Users/me/Projects/victris/split/target-repo-quick > $O/crate-build.txt 2>&1 || { grep -E "^error" -A8 $O/crate-build.txt | head -40; echo FAILED; exit 1; }
cd crates/gpusearch
grep Executable $O/crate-build.txt | sed -E 's/.*\((.*)\)$/\1/' | while read t; do n=${${t:t}%-*}; ( $t --nocapture > $O/crate-$n.txt 2>&1; echo "$n: $(grep -E 'test result|panicked|FAILED' $O/crate-$n.txt | tr '\n' ' ')" ) & done; wait; echo DONE
