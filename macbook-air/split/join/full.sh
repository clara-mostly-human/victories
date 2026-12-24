# all tests of my branch: search on the GPU, engine, bot. In the background, results in full.txt
cd /Users/me/Projects/victris/split/join
export PATH=$HOME/.cargo/bin:$PATH
nice -n 12 cargo test --release --offline -j 2 --manifest-path w2/field-marshal/Cargo.toml -p victris-gpusearch -p victris-engine -p marshal --target-dir target2 --no-fail-fast -- --test-threads 1 > full.txt 2>&1
echo "ended $?" >> full.txt
