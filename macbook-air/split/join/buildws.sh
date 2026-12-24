export PATH=$HOME/.cargo/bin:$PATH
cd /Users/me/Projects/victris/split/join/w4/field-marshal
nice -n 15 cargo build --release --offline -j 2 --workspace --target-dir ../../target4 > ../../build-ws.txt 2>&1
echo "BUILD exit $? $(date)" >> ../../build-ws.txt
