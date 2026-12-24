cd /private/tmp/claude-501/s/780094771699/scratchpad/waves-kit14
export CARGO_BUILD_JOBS=3 MODELS=/private/tmp/claude-501/s/780094771699/scratchpad/ane-v11d NETS=/Volumes/Projects/victris/data/scout-nets/isolation-c160-p140
date -u +%T; taskpolicy -b nice -n 20 sh mini-check-13.sh /Volumes/Projects/victris-waves build; echo "script exit $?"; date -u +%T
cd /Volumes/Projects/victris-waves/field-marshal
taskpolicy -b nice -n 20 cargo build --release -p marshal > /private/tmp/claude-501/s/780094771699/scratchpad/waves-kit14/marshal.log 2>&1; echo "marshal exit $?"; date -u +%T
taskpolicy -b nice -n 20 cargo test --release -p victris-gpusearch --test shots --test memory --test wave --test joint --no-run > /private/tmp/claude-501/s/780094771699/scratchpad/waves-kit14/tests-build.log 2>&1; echo "tests built $?"; date -u +%T
