export PATH=/Users/me/.cargo/bin:$PATH CARGO_BUILD_JOBS=2
cd /Users/me/Projects/victris/race/src-543a/field-marshal
taskpolicy -c utility cargo build --release -p marshal --target-dir ../../src-3140/field-marshal/target-cpu --bin grow3 > $1 2>&1; r=$?; [ $r = 0 ] && cp ../../src-3140/field-marshal/target-cpu/release/grow3 /Users/me/Projects/victris/race/bin/fed/grow3-543a; echo EXIT $r >> $1
