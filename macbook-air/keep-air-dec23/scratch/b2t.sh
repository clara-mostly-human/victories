export PATH=/Users/me/.cargo/bin:$PATH CARGO_BUILD_JOBS=4
cd /Users/me/Projects/victris/air-gpu/field-marshal
export CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo build --release -p marshal --features gpu --target-dir target-dev --bin grow3 > $1 2>&1; r=$?; [ $r = 0 ] && cp target-dev/release/grow3 /Users/me/Projects/victris/race/bin/fed/grow3-trio; echo EXIT $r >> $1
