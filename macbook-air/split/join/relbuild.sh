cd /Users/me/Projects/victris/split/join
export PATH=$HOME/.cargo/bin:$PATH
nice -n 5 cargo build --release --offline -j 3 --manifest-path w2/field-marshal/Cargo.toml -p marshal --bin marshal --bin arena --target-dir target2 > relbuild3.txt 2>&1
echo "ended $?" >> relbuild3.txt
nice -n 12 cargo test --no-run --release --offline -j 2 --manifest-path w2/field-marshal/Cargo.toml -p victris-gpusearch -p victris-engine -p marshal --target-dir target2 > fullbuild3.txt 2>&1
echo "ended $?" >> fullbuild3.txt
zsh full.sh
