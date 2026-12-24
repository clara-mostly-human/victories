export PATH=/Users/me/.cargo/bin:$PATH CARGO_BUILD_JOBS=3
cd /Users/me/Projects/victris/race/src-0919/field-marshal
cargo build --release -p marshal --target-dir target-cpu --bin grow3 > $1 2>&1; r=$?; [ $r = 0 ] && cp target-cpu/release/grow3 /Users/me/Projects/victris/race/bin/fed/grow3-0919; echo EXIT $r >> $1
