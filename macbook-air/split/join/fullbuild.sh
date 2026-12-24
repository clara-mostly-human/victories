cd /Users/me/Projects/victris/split/join
export PATH=$HOME/.cargo/bin:$PATH
nice -n 12 cargo test --no-run --release --offline -j 2 --manifest-path w2/field-marshal/Cargo.toml -p victris-gpusearch -p victris-engine -p marshal --target-dir target2 > fullbuild.txt 2>&1
echo "ended $?" >> fullbuild.txt
