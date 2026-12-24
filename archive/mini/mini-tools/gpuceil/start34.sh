#!/bin/sh
cd /private/tmp/claude-501/s/780094771699/scratchpad/gpuceil
while ! grep -q BUILD_DONE ../waves-kit/build.log; do sleep 2; done
[ "$(grep -c 'exit 0' ../waves-kit/build.log)" = 2 ] || { echo "BUILD FAILED, queue not started" >> gaps9.log; exit 1; }
exec python3 -I gaps10.py q34.json >> gaps9.log 2>&1
