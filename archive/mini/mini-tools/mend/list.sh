#!/bin/sh
# the new turn list on the chip: values and lists with both switches on, then moves of 450 ms with the switches off (0) and on (1) by turns
S=/private/tmp/claude-501/s/780094771699/scratchpad; N=/Volumes/Projects/victris/data/scout-nets; M=/Volumes/Projects/victris-mend; F=/private/tmp/claude-501/-Volumes-Projects-infra-ha/d709f834-ce23-484e-912a-69534535f8e0/tasks/bwbn45mgn.output
until grep -q "built\|error" $F; do sleep 2; done
cd $M/field-marshal/crates/gpusearch
sed -i '' 's/lead_at: 256, corner: \[2, 2\], \.\.PvConfig/lead_at: 256, corner: [2, 2], reach: std::env::var("SPEED_LIST").is_ok(), whole: std::env::var("SPEED_LIST").is_ok(), ..PvConfig/' examples/speed.rs
sed -i '' 's/corner: \[3, 1\], blind: \[true, false\], \.\.PvConfig/corner: [3, 1], blind: [true, false], reach: std::env::var("SPEED_LIST").is_ok(), whole: std::env::var("SPEED_LIST").is_ok(), ..PvConfig/' tests/metal.rs
git diff --stat | cat; cd ../..
CARGO_BUILD_JOBS=2 taskpolicy -b cargo build --release -p victris-gpusearch --example speed > $S/mend/list.log 2>&1 && CARGO_BUILD_JOBS=2 taskpolicy -b cargo test --release -p victris-gpusearch --test metal --no-run >> $S/mend/list.log 2>&1 || { tail -5 $S/mend/list.log; exit 1; }
T=$PWD/$(grep -o "target/release/deps/metal-[0-9a-f]*" $S/mend/list.log | tail -1); X=$PWD/target/release/examples/speed; cd crates/gpusearch
python3 -I $S/quiet2.py; echo "values, switches on"; SPEED_LIST=1 GPUSEARCH_NETS=$N/isolation-c220-p200 $T --nocapture 2>&1 | grep "values off\|test result\|panicked"
for i in 1 2 3; do for w in 0 1; do python3 -I $S/quiet2.py >/dev/null; echo "list $w, $i, $(date -u +%T)"; (if [ $w = 1 ]; then export SPEED_LIST=1; fi; $X $N/isolation-c220-p200 450 100 800000 8 2k1w2048n512 2>&1 | grep "new lines a move" | sed 's/ on top.*over time/; over time/; s/; store.*//'); done; done
date -u +"%T done"
