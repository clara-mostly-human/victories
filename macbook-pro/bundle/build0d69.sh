#!/bin/bash
# the tests of 0d6995e31, built three at a time at the lowest priority
S=/Users/me/Projects/victris/scratch; . $S/env.sh; cd $S/src-0d69/field-marshal
until ! pgrep -f '^/bin/bash ./prebuild' > /dev/null; do sleep 1; done
nice -n 19 cargo test -j 3 --release --locked -p victris-gpusearch --lib --test metal --test memory --test pause --test shots --test undone --no-run && nice -n 19 cargo test -j 3 --release --locked -p victris-forest --no-run; echo "tests built $? $(date +%T)"
