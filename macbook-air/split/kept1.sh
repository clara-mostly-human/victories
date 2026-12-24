#!/bin/zsh
# builds examples/kept, then: a quick check that one line under way = one at a time, then the first comparison
cd /Users/me/Projects/victris/split/live/field-marshal; export PATH=$HOME/.cargo/bin:$PATH; O=../../out/kept
cargo build --release --offline -p victris-engine --example kept --target-dir ../../target-kept > $O/build.txt 2>&1; echo rc $? >> $O/build.txt
cp ../../target-kept/release/examples/kept ../../bin-kept1
cd ../..; ./bin-kept1 arena-21 nets/w128x64.s1.json 2 2 2000 0 2000,0 2000,1,1 2000,1,0 > out/kept/equal.txt 2>&1
./bin-kept1 arena-21 nets/w128x64.s1.json 15 5 100000 100 20000,0 10000,0 20000,107,0 20000,107,1 20000,107,0,1 > out/kept/first.txt 2>&1; echo rc $? >> out/kept/first.txt
