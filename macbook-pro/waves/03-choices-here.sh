#!/bin/sh
# As 02-choices.sh, for the head of claude/project-thread-xg7ap1 from "lines without room" on: which settings of the search in waves
# choose best at 655,000 lines, against the search of 1.2 million lines. The M1 Max does part 1, the Air part 2 (a choice doesn't hang
# on the machine). From the crate's workspace (field-marshal):
#   sh 03-choices.sh PART FOLDER_WITH_arena-21.w512x256.json OUT.txt
# (that network is in gpu-search/waves-live-size.zip; md5 7e340098e1a7a32b4feb88ff34a3d79e)

run() { /Users/me/Projects/victris/scratch/waves/bin/choices-5c7124fab arena-21 /Users/me/Projects/victris/scratch/live/nets/arena-21.json 1 0-24,100-124 655000 $3 >> "$2"; }
# NAME:gpuwaves:WIDTH:SHARE:FIRST:CAP:PAIR_N:SEQ:GROW
case $1 in
1) set -- "$2" "$3"
   for w in 2048 4096; do for s in 0.25 0.05; do run "$1" "$2" "n$w-s$s:gpuwaves:$w:$s:32:1:64:4:1"; done; done
   for g in 0.5 2; do run "$1" "$2" "n4096-g$g:gpuwaves:4096:0.25:32:1:64:4:$g"; done
   run "$1" "$2" "n4096-c2:gpuwaves:4096:0.25:32:2:64:4:1" ;;
2) set -- "$2" "$3"
   run "$1" "$2" "n8192-s0.25:gpuwaves:8192:0.25:32:1:64:4:1"
   run "$1" "$2" "n1024-s0.25:gpuwaves:1024:0.25:32:1:64:4:1"
   run "$1" "$2" "n512-s0.25:gpuwaves:512:0.25:32:1:64:4:1"
   run "$1" "$2" "n4096-c.5:gpuwaves:4096:0.25:32:0.5:64:4:0.5"
   for q in 1 8 16; do run "$1" "$2" "n4096-q$q:gpuwaves:4096:0.25:32:1:64:$q:1"; done
   run "$1" "$2" "n4096-p1000:gpuwaves:4096:0.25:32:1:1000:4:1" ;;
esac
