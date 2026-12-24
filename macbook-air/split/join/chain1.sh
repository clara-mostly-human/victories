cd /Users/me/Projects/victris/split/join
export PATH=$HOME/.cargo/bin:$PATH
while ! grep -q "^ended" fullbuild.txt; do sleep 2; done
git -C w2 pull -q --ff-only ../w3 claude/solver-saves && git -C w2 log -1 --format=%h
nice -n 6 cargo build --release --offline -j 3 --manifest-path w2/field-marshal/Cargo.toml --target-dir target2 -p marshal --bin arena --bin marshal --bin hiddenworth --bin workadd --bin workcheck > bw19.txt 2>&1
tail -1 bw19.txt | cut -c1-90
cp target2/release/arena games/arena-m; cp target2/release/marshal rel/marshal-m; cp target2/release/workadd target2/release/workcheck games/; cp target2/release/hiddenworth games/hiddenworth20
date
