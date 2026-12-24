#!/bin/zsh
# lay3.sh: lays out the corrected lessons fetched from the cloud, all three maps
cd /Users/me/Projects/victris/accel
for m in columns:col pillars:pil arena:open; do nice -n 3 target/release/netbench spread ${m%:*}-21 data/fix-${m#*:}/sp3 8 4 data/cloud/earned/${m%:*}/*.az; done; date +%T
