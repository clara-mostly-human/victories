#!/bin/bash
# full.sh K: waits until lessons file K is full (or the program has ended), counts its shots and zips it for upload, named by its first game number
S=/Users/me/Projects/victris/scratch; cd $S/selfplay/run5; k=$1; n=$((k * 500))
until [ -e columns-21-cover/g$((k + 1)).az ] || ! pgrep -x batchplay > /dev/null; do sleep 10; done
date +%T; f=columns-21-cover/g$k.az; [ -e $f ] || { echo "no file $k"; exit 1; }
./cover columns-21 $f; cp $f up/columns-cover-$n.az; cd up; rm -f columns-cover-$n.zip; zip -q -9 columns-cover-$n.zip columns-cover-$n.az; ls -l columns-cover-$n.zip; tail -1 ../columns-21-cover.log; tail -1 $S/watch.log | cut -c1-110
