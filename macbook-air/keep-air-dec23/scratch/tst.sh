export PATH=/Users/me/.cargo/bin:$PATH CARGO_BUILD_JOBS=2
cd /Users/me/Projects/victris/air-gpu/field-marshal
export PATH=$HOME/.cargo/bin:$PATH CARGO_BUILD_JOBS=2 CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo test --release -p marshal --features gpu --target-dir target-gpu --lib -- "$@" --nocapture > $S/t.txt 2>&1; echo EXIT $? >> $S/t.txt
