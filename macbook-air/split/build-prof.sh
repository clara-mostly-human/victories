#!/bin/zsh
# build-speed.sh BIN: the author's `speed` example of what is checked out in gpu-new/repo (full link-time optimisation, as the bot has)
cd /Users/me/Projects/victris/split/gpu-new/prof/field-marshal; export PATH=$HOME/.cargo/bin:$PATH; S=/Users/me/Projects/victris/split
cargo build --release --offline -p victris-gpusearch --example speed --target-dir $S/target-prof 2>&1 | grep -E "^(error|warning)|Finished" -A8 | head -30
rm -f $S/$1; cp $S/target-prof/release/examples/speed $S/$1; echo BUILT
