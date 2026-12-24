#!/bin/sh
cd /private/tmp/claude-501/s/780094771699/scratchpad/gpuceil
while pgrep -f "gaps10.py q32.json" >/dev/null; do sleep 2; done
exec python3 -I gaps10.py q33.json >> gaps9.log 2>&1
