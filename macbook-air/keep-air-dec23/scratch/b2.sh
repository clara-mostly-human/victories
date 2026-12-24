cd /Users/me/Projects/victris/air-gpu/field-marshal
export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_PROFILE_RELEASE_STRIP=none CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo build --release -p marshal --features gpu --target-dir target-dev --bin grow3 > $1 2>&1; r=$?; [ $r = 0 ] && rm -f /Users/me/Projects/victris/race/bin/fed/grow3-mill && cp target-dev/release/grow3 /Users/me/Projects/victris/race/bin/fed/grow3-mill; echo EXIT $r >> $1
