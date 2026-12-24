export PATH=$HOME/.cargo/bin:$PATH
cd /Users/me/Projects/victris/split/join/w4/field-marshal
nice -n 5 cargo test --release --offline -j 4 --workspace --target-dir ../../target4 > ../../test-ws.txt 2>&1
echo "TEST exit $? $(date)" >> ../../test-ws.txt
nice -n 5 cargo build --release --offline -j 4 --workspace --target-dir ../../target4 > ../../build-ws.txt 2>&1
echo "BUILD exit $? $(date)" >> ../../build-ws.txt
