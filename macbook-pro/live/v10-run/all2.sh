#!/bin/bash
# after the arena games on 1ccf1d5b7: 87dbd5418 is built, then parts gpu, lost and v10, then the games map by map
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/v10-run
until grep -q 'PART ENDED: games arena-21' all.out; do sleep 0.3; done
pkill -f '[.]/all[.]sh'; pkill -x arena; sleep 1
mv v10-check-output.txt v10-check-1ccf1d5b7.txt
echo "$(date +%T) building"
(cd $S/live/src6/field-marshal && cargo build --release -p victris-gpusearch -p marshal --examples --bins && cargo test --release -p victris-gpusearch --no-run) > $S/live/build6.log 2>&1; echo "build exit $?"
for p in gpu lost v10 "games arena-21" "games columns-21" "games pillars-21"; do sh gpu-search/v10-check.sh $S/live/src6 $p; echo "PART ENDED: $p"; done
echo "$(date +%T) ALL ENDED"
