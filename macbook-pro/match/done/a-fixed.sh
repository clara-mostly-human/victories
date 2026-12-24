#!/bin/bash
# the tests of the two versions with the fix for slow clearings: 34d191800 (v11) and 761c5db66 (v12)
S=/Users/me/Projects/victris/scratch; N=$S/live/nets
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
one() {  # COMMIT FOLDER TEST...
  local c=$1 d=$2; shift 2; cd $S/live/$d/field-marshal
  { echo "$c, Apple M1 Max, $(date)"; uptime; cargo test --release -p victris-gpusearch --no-run
    for t in "$@"; do echo "== test $t"; GPUSEARCH_ALONE=1 GPUSEARCH_NETS=$N cargo test --release -p victris-gpusearch --test $t -- --nocapture --test-threads=1; echo "test exit $?"; done; uptime; } > $S/live/tests-$c-m1max.txt 2>&1
}
one 34d191800 src36 metal shots memory flow
one 761c5db66 src37 pause metal shots memory flow
