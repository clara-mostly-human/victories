#!/bin/bash
# once the set of 6 games under way has ended: the side-by-side check of 435299d15, then sets 2 to 4 of the games on it if every
# step was clean, else on c979d7607 (each version's sets in a file of their own)
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live
while kill -0 8141 2> /dev/null; do sleep 1; done
echo "== $(date +%T) first set ended"
sh ./side-by-side-check.sh $S/live/src3 $S/live/nets
V=c979d7607; SRC=$S/live/src
if [ "$(grep -c '^exit 0' side-by-side-output.txt)" = 7 ] && ! grep -q '^exit [1-9]' side-by-side-output.txt; then
  cd $S/live/src3/field-marshal
  cargo build --release -p victris-gpusearch -p marshal --examples --bins > $S/live/build2.log 2>&1; echo "build exit $?"
  cargo test --release -p victris-gpusearch --test flow --test kernels > $S/live/tests2.txt 2>&1; a=$?
  cargo test --release -p marshal --test pvflow -- --nocapture >> $S/live/tests2.txt 2>&1; b=$?
  echo "flow and kernels exit $a, pvflow exit $b"
  if [ $a = 0 ] && [ $b = 0 ]; then V=435299d15; SRC=$S/live/src3; fi
fi
cd $SRC/field-marshal
for k in 2 3 4; do
  echo "== $(date +%T) games, seed $k, $V"
  ARENA_THINK=1 target/release/arena --pairs 1 --seed $k --threads 1 --a $S/live/books/flow.json --b $S/live/books/live.json > $S/live/games-$V-seed$k.txt 2>&1
  echo "exit $?"
done
echo "== $(date +%T) games ended"
