#!/bin/sh
# 883a49d6c's release once more, all tests, after the speed test: the first time a timing test (chipwaves) failed on the busy machine
S=/private/tmp/claude-501/s/780094771699/scratchpad; cd /Volumes/Projects/victris
while pgrep -f "waves-kit8/run8.sh" >/dev/null; do sleep 3; done
date -u +"%T starting"
data/bin/fleet release build --ref 883a49d6c --note "spy-master: the search on the whole chip, core and waves together (off unless the playbook asks)" > $S/build-spy13b.log 2>&1; echo "exit $?" >> $S/build-spy13b.log
date -u +%T; tail -4 $S/build-spy13b.log | cut -c1-250
