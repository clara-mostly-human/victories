#!/bin/zsh
cd /Users/me/Projects/victris/accel
/private/tmp/claude-502/s/972169237430/scratchpad/cmlenv/bin/python src/ane.py ../victories/field-marshal/models/pv/arena-21.json data/test.bin 1024x512 2>&1 | grep -v -i "warn\|Running\|passes\|^$"
