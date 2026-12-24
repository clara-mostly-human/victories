#!/bin/sh
cd /private/tmp/claude-501/s/780094771699/scratchpad; python3 -I pil90.py bundle | tee p90new.txt
python3 -I exact.py p90new.txt
python3 -I scoutlines.py | grep -E "v2[012]|spy-master v1[67]"; date -u +%T
