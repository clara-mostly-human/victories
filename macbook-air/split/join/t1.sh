cd /Users/me/Projects/victris/split/join
export PATH=$HOME/.cargo/bin:$PATH
nice -n 5 cargo test --release --offline -j 2 --manifest-path w2/field-marshal/Cargo.toml -p marshal --test hidden --target-dir target2 -- --test-threads 1 > t1.txt 2>&1
echo "ended $?" >> t1.txt
[[ $(tail -1 t1.txt) == "ended 0" ]] && zsh full.sh
