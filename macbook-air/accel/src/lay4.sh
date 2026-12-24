#!/bin/zsh
# lay4.sh: lays out all corrected lessons fetched by 6:30 AM (columns: sp4 replaces sp3; pillars: sp4 replaces sp3 too)
cd /Users/me/Projects/victris/accel; E=data/cloud/earned; s() { nice -n 10 target/release/netbench spread "$@"; date +%T; }
s columns-21 data/fix-col/sp4 8 4 $E/columns/g292000.az $E/columns/g296000.az $E/columns/g296001.az $E/columns4/*.az
s pillars-21 data/fix-pil/sp4 8 4 $E/pillars/*.az $E/pillars4/*.az
s arena-21 data/fix-open/sp4 8 4 data/les-open2/*.az
