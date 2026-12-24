#!/bin/zsh
# sl.sh LIST SLACK...: the same positions at 4 ticks with each slack
cd /Users/me/Projects/victris/race
l=$1; shift; for s in "$@"; do ./at.sh sl-${l%.txt}-$s 4 g5.txt $l --mill-solves 16 --mill-slack $s; done; echo done > runs/sl-${l%.txt}.done
