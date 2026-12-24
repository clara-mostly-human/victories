#!/bin/zsh
# tests.sh: builds the bot's and the batch search's tests at the checked-out commit and runs them side by side
cd /Users/me/Projects/victris/split/live/field-marshal; export PATH=$HOME/.cargo/bin:$PATH; T=../../target-test; O=../../out/tests; mkdir -p $O; rm -f $O/*
cargo test --offline -p marshal -p victris-engine --lib --test batched --test framewait --test known --test pvguess --test pvkept --test pvopen --test pvplan --test tracker --target-dir $T --no-run > $O/build.log 2>&1; echo rc $? >> $O/build.log
for x in $(grep -oE '\(.*/out/[a-z_]+-[0-9a-f]+\)|\(.*/deps/[a-z_]+-[0-9a-f]+\)' $O/build.log | tr -d '()'); do
  n=$(basename $x); case $x in /*) p=$x;; *) p=$PWD/$x;; esac
  d=$PWD/crates/bot; [[ $n == batched* || $n == victris_engine* ]] && d=$PWD/crates/engine
  (cd $d; $p > /Users/me/Projects/victris/split/out/tests/$n.txt 2>&1; echo rc $? >> /Users/me/Projects/victris/split/out/tests/$n.txt) &
done; wait; echo all done >> $O/build.log
