#!/bin/bash
# t.sh LOG SECONDS cargo-args...: runs cargo in the clone, output to LOG, and waits up to SECONDS for its end
. /Users/me/Projects/victris/scratch/env.sh; cd /Users/me/Projects/victris/repo/field-marshal
log=$1; most=$2; shift 2; rm -f $log
(cargo "$@" > $log 2>&1; echo "exit $?" >> $log) &
for i in $(seq $most); do sleep 1; grep -q '^exit' $log 2>/dev/null && break; done
grep -vE '^\s+Compiling' $log
