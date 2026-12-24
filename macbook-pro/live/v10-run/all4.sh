#!/bin/bash
# after the arena games on 87dbd5418: parts gpu and lost on 3786fcc60 (src8), then columns and pillars
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/v10-run
until grep -q 'PART ENDED: games arena-21' all2.out; do sleep 0.3; done
pkill -f '[.]/all2[.]sh'; pkill -x arena; sleep 1
mv v10-check-output.txt v10-check-87dbd5418.txt
while ! grep -q '^exit' $S/live/build8.log; do sleep 1; done; tail -1 $S/live/build8.log
for p in gpu lost; do sh gpu-search/v10-check.sh $S/live/src8 $p; echo "PART ENDED: $p"; done
while ! grep -q '^exit' $S/live/build9.log; do sleep 1; done
{ echo "e75aee5bb, Apple M1 Max, $(date)"; uptime; GPUSEARCH_SPENT=1 $S/live/src9/field-marshal/target/release/examples/speed $S/live/nets 450 100 500000 6 3,3d3,3d12,2w2048; echo "exit $?"; } > $S/live/spent-e75aee5bb-m1max.txt 2>&1; echo "SPENT ENDED"
for p in "games columns-21" "games pillars-21"; do sh gpu-search/v10-check.sh $S/live/$(cat next-src) $p; echo "PART ENDED: $p"; done
echo "$(date +%T) ALL ENDED"
