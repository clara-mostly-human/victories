export PATH=$HOME/.cargo/bin:$PATH
cd /Users/me/Projects/victris/split/join/w4/field-marshal
nice -n 5 cargo test --release --offline -j 4 --workspace --target-dir ../../target4 > ../../test-ws2.txt 2>&1
echo "TEST exit $? $(date)" >> ../../test-ws2.txt
