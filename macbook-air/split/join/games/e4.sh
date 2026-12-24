# builds the program with the reload switch, tests it
cd /Users/me/Projects/victris/split/join
export PATH=$HOME/.cargo/bin:$PATH
nice -n 5 cargo build --release --offline -j 3 --manifest-path w2/field-marshal/Cargo.toml --target-dir target2 -p marshal --bin arena --bin marshal --bin hiddenworth > bw10.txt 2>&1 || exit 1
cp target2/release/arena games/arena-h; cp target2/release/hiddenworth games/hiddenworth12; cp target2/release/marshal rel/marshal-h
nice -n 10 cargo test --release --offline -j 2 --manifest-path w2/field-marshal/Cargo.toml --target-dir target2 -p marshal --lib --test unseen --test hidden > th9.txt 2>&1
