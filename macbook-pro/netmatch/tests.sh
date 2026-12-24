#!/bin/bash
# the GPU search's own tests, with the new inputs, once the measurements of after100.sh are over
S=/Users/me/Projects/victris/scratch; while pgrep -f after100.sh > /dev/null; do sleep 1; done
cd /Users/me/Projects/victris/repo/field-marshal/crates/gpusearch
for t in kernels metal flow; do echo "$(date +%T) test $t"; T=$(sed -n "s|.*Executable tests/$t.rs (\(.*\))|\1|p" $S/netmatch/build-tests.log); $T --test-threads=1 2>&1 | tail -30 | cut -c1-300; done
echo "$(date +%T) end"
