#!/bin/sh
# compiles the mended cores test and runs it 12 times at the release's low priority
S=/private/tmp/claude-501/s/780094771699/scratchpad; cd /Volumes/Projects/victris-ocean/field-marshal
CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 cargo test --release -p victris-gpusearch --test cores --no-run > $S/mend/cores-build.log 2>&1 || { grep -A6 "^error" $S/mend/cores-build.log | head -30; exit 1; }
T=$PWD/$(grep -o "target/release/deps/cores-[0-9a-f]*" $S/mend/cores-build.log | tail -1); cd crates/gpusearch; date -u +"%T compiled"
for i in $(seq 1 12); do taskpolicy -b nice -n 20 $T > $S/mend/cores12-$i.log 2>&1; echo "$(date -u +%T) run $i exit $? $(grep "panicked\|test result" $S/mend/cores12-$i.log | head -4 | tr '\n' ' ' | cut -c1-400)"; done
