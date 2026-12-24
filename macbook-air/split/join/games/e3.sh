# builds the program with the zone in the end worth, tests it
cd /Users/me/Projects/victris/split/join
export PATH=$HOME/.cargo/bin:$PATH
nice -n 5 cargo build --release --offline -j 3 --manifest-path w2/field-marshal/Cargo.toml --target-dir target2 -p marshal --bin arena --bin marshal --bin hiddenworth > bw9.txt 2>&1 || exit 1
cp target2/release/arena games/arena-g; cp target2/release/hiddenworth games/hiddenworth11; cp target2/release/marshal rel/marshal-g
nice -n 10 cargo test --release --offline -j 2 --manifest-path w2/field-marshal/Cargo.toml --target-dir target2 -p marshal --lib --test hidden > th8.txt 2>&1
