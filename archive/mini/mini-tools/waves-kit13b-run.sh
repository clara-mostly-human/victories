cd /private/tmp/claude-501/s/780094771699/scratchpad/waves-kit13b
export CARGO_BUILD_JOBS=4 MODELS=/private/tmp/claude-501/s/780094771699/scratchpad/ane-v11d
r() { echo "== $1 $2"; NETS=/Volumes/Projects/victris/data/scout-nets/$1 taskpolicy -b nice -n 20 sh mini-check-13.sh /Volumes/Projects/victris-waves $2; echo "script exit $?"; date -u +%T; }
r isolation-c100-p90 build && r isolation-c100-p90 tests; r isolation-c140-p90 tests
echo "== isolation-c140-p90 check"; NETS=/Volumes/Projects/victris/data/scout-nets/isolation-c140-p90 sh mini-check-13.sh /Volumes/Projects/victris-waves check; echo "script exit $?"; date -u +%T
