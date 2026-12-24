#!/bin/bash
# when the first of the old list's two solvers has ended its job: the new list on the two slow cores
S=/Users/me/Projects/victris/scratch; cd $S/seven/shotless
while ! grep -q '^exit' build.log; do sleep 2; done; grep -q '^exit 0' build.log || exit
cp $S/seven/src-7cd1/field-marshal/target/release/grow3 ./grow3
while [ $(pgrep -f 'ticks work/hard' | wc -l) -ge 2 ]; do sleep 2; done
rm -f $S/seven/slow; ./run.sh slow 2 >> first.log; date >> first.log
