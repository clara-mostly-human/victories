cd /Users/me/Projects/victris/split/join
C="cargo --offline"
nice -n 5 cargo build --release --offline -j 4 --manifest-path hid/field-marshal/Cargo.toml --target-dir target -p marshal --bin marshal --bin arena --bin hiddenturns > bh.txt 2>&1; echo "ended build $?" >> bh.txt
nice -n 5 cargo test --release --offline -j 4 --manifest-path hid/field-marshal/Cargo.toml -p marshal --test hidden --target-dir target -- --nocapture --test-threads 1 > th.txt 2>&1; echo "ended test $?" >> th.txt
