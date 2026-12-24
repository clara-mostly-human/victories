export PATH=$HOME/.cargo/bin:$PATH
cd /Users/me/Projects/victris/split/join/w4/field-marshal
nice -n 12 cargo test --release --offline -j 2 --target-dir ../../target4 -p marshal --lib --tests > ../../test4.txt 2>&1
echo "TEST exit $? $(date)" >> ../../test4.txt
nice -n 12 cargo test --release --offline -j 2 --target-dir ../../target4 -p victris-engine -p victris-gpusearch > ../../test4b.txt 2>&1
echo "TEST exit $? $(date)" >> ../../test4b.txt
