#!/bin/sh
until grep -q RELEASE_EXIT /private/tmp/claude-501/s/780094771699/scratchpad/v10d/release.log && grep -q TB_EXIT /private/tmp/claude-501/s/780094771699/scratchpad/v10d/testbuild.log; do sleep 5; done
grep -q "RELEASE_EXIT 0" /private/tmp/claude-501/s/780094771699/scratchpad/v10d/release.log && grep -q "TB_EXIT 0" /private/tmp/claude-501/s/780094771699/scratchpad/v10d/testbuild.log || { echo NOT_STARTED >> /private/tmp/claude-501/s/780094771699/scratchpad/v10d/release.log; exit 1; }
cd /private/tmp/claude-501/s/780094771699/scratchpad/gpuceil && python3 -I gaps14.py q15.json hold &
python3 -I /private/tmp/claude-501/s/780094771699/scratchpad/v10d/watchdog.py
