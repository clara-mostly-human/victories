#!/bin/zsh
cd /Users/me/Projects/victris/accel
B=target/release/netbench; N=../victories/field-marshal/models/pv/arena-21.json
$B time arena-21 $N data/test.az 1
$B time arena-21 $N data/test.az 10
target/release/pvbench --net $N --ticks 12 --quiet
$B init arena-21 data/train.az data/init.json 128 64
$B dump arena-21 data/train.az data/train.bin
$B dump arena-21 data/test.az data/test.bin
