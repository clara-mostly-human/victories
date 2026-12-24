#!/bin/zsh
cd /Users/me/Projects/victris/accel
until grep -q done out/build3.state && grep -q done out/gen2.state; do sleep 0.3; done
cp target/release/grow3 bin/solvernew; dsymutil target/release/grow3 -o bin/solvernew.dSYM
./polite.sh prof3 ./src/profile2.sh 3 12
