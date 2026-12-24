cd /Users/me/Projects/victris/air-gpu/field-marshal
cargo build --release -p marshal --features gpu --target-dir target-gpu --bin grow3 > $1 2>&1; echo EXIT $? >> $1
