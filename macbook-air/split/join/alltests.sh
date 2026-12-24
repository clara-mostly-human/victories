# the tools of w2 first, then all tests of the release's clone
cd /Users/me/Projects/victris/split/join
nice -n 5 cargo build --release --offline -j 3 --manifest-path w2/field-marshal/Cargo.toml --target-dir target -p marshal --bin margins --bin hiddenturns --bin refight > bw2.txt 2>&1; echo "ended $?" >> bw2.txt
cp target/release/margins games/margins2; cp target/release/hiddenturns games/hiddenturns2; cp target/release/refight games/refight2
nice -n 5 cargo test --release --offline -j 3 --manifest-path hid/field-marshal/Cargo.toml -p victris-gpusearch -p marshal -p victris-engine --target-dir target --no-fail-fast -- --test-threads 2 > thid.txt 2>&1; echo "ended $?" >> thid.txt
