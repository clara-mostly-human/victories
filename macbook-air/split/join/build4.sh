export PATH=$HOME/.cargo/bin:$PATH
cd /Users/me/Projects/victris/split/join/w4/field-marshal
nice -n 4 cargo build --release --offline -j 4 --target-dir ../../target4 -p marshal --bin marshal --bin arena > ../../build4.txt 2>&1
echo "BUILD exit $? $(date)" >> ../../build4.txt
cd ../../w5/field-marshal
nice -n 6 cargo build --release --offline -j 3 --target-dir ../../target5 -p marshal --bin arena > ../../build5.txt 2>&1
echo "BUILD exit $? $(date)" >> ../../build5.txt
cd ../..
zsh test4.sh
