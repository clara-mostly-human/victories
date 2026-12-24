#!/bin/bash
# hand-overs written down ahead of time by a second thread (hand-over-ahead.patch on 86bffad8d): whole searches with 0 and 12 ahead, twice by turns; then the hand-over alone
S=/Users/me/Projects/victris/scratch
until grep -q '^exit' $S/build28.log; do sleep 1; done
cd $S/live/src28/field-marshal; E=target/release/examples
{ echo "86bffad8d with hand-over-ahead.patch, Apple M1 Max, $(date)"; uptime
  for again in 1 2; do for a in 0 12; do echo "== GPUSEARCH_AHEAD=$a speed 450 100 1200000 10 2k0w2048n512"; GPUSEARCH_AHEAD=$a $E/speed $S/live/nets 450 100 1200000 10 2k0w2048n512; echo "(exit $?)"; done; done
  echo "== GPUSEARCH_AHEAD=0 hand 8000 2"; GPUSEARCH_AHEAD=0 $E/hand $S/live/nets 8000 2; echo "(exit $?)"
  echo "== GPUSEARCH_AHEAD=12 hand 8000 2"; GPUSEARCH_AHEAD=12 $E/hand $S/live/nets 8000 2; echo "(exit $?)"; uptime; } > $S/live/hand-over-ahead-m1max.txt 2>&1
