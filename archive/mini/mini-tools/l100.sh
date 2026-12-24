#!/bin/sh
cd /private/tmp/claude-501/s/780094771699/scratchpad; python3 -I live100.py bundle | tee l100new.txt
python3 -I exact.py l100new.txt
python3 -I scoutlines.py | grep -E "v2[012]|spy-master v1[67]"; date -u +%T
