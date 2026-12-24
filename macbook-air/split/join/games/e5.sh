cd /Users/me/Projects/victris/split/join
export PATH=$HOME/.cargo/bin:$PATH
nice -n 5 cargo build --release --offline -j 6 --manifest-path w2/field-marshal/Cargo.toml --target-dir target2 -p marshal --bin arena --bin guided --bin marshal > bw11.txt 2>&1 || exit 1
cp target2/release/arena games/arena-i; cp target2/release/guided games/guided-i; cp target2/release/marshal rel/marshal-i
cd games
sed -i '' 's/export ARENA_THINK=1 /export ARENA_THINK=1 ARENA_CHANGED=1 /' two3.sh
nohup zsh two3.sh arena-i 312 340 h4:v12:hid3k e3:own8p:v11 > two11.log 2>&1 &
THREADS=1 nohup zsh two3.sh arena-i 341 360 e3:own8p:v11 h4:v12:hid3k > two12.log 2>&1 &
