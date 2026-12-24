#!/bin/bash
# after the arena games on 87dbd5418: parts gpu and lost on my copy with the two changes (src7), then columns and pillars
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/v10-run
until grep -q 'PART ENDED: games arena-21' all2.out; do sleep 0.3; done
pkill -f '[.]/all2[.]sh'; pkill -x arena; sleep 1
mv v10-check-output.txt v10-check-87dbd5418.txt
while ! grep -q '^exit' $S/live/build7.log; do sleep 1; done; tail -1 $S/live/build7.log
for p in gpu lost; do sh gpu-search/v10-check.sh $S/live/src7 $p; echo "PART ENDED: $p"; done
for p in "games columns-21" "games pillars-21"; do sh gpu-search/v10-check.sh $S/live/$(cat next-src) $p; echo "PART ENDED: $p"; done
echo "$(date +%T) ALL ENDED"
