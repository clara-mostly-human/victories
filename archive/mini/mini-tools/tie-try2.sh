cd /Volumes/Projects/victris-waves/field-marshal
GPUSEARCH_NETS=/Volumes/Projects/victris/data/scout-nets/isolation-c100-p90 CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 cargo test --release -p victris-gpusearch --test ocean -- --nocapture it_is_the > /private/tmp/claude-501/s/780094771699/scratchpad/tie2.txt 2>&1
git diff > /private/tmp/claude-501/s/780094771699/scratchpad/tie-try2.patch; git checkout -q -- crates/gpusearch/tests/ocean.rs; git status --short | head -3
grep -E "^error|SAID|OFF|panicked|test result" -A1 /private/tmp/claude-501/s/780094771699/scratchpad/tie2.txt | cut -c1-260 | head -40; grep -c SAID /private/tmp/claude-501/s/780094771699/scratchpad/tie2.txt; date -u +%T
