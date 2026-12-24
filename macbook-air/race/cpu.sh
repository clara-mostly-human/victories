#!/bin/zsh
# builds today's CPU solver (race/src-eb249) to bin/fed/grow3-eb249
export PATH=/Users/me/.cargo/bin:$PATH CARGO_BUILD_JOBS=2 RUSTFLAGS="-C target-cpu=native"
cd /Users/me/Projects/victris/race/src-eb249/field-marshal
cargo build --release -p marshal --target-dir target-cpu --bin grow3 > $1 2>&1; r=$?; [ $r = 0 ] && cp target-cpu/release/grow3 /Users/me/Projects/victris/race/bin/fed/grow3-eb249; echo EXIT $r >> $1
