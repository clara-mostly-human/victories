#!/bin/zsh
# batched live search, big network: how much under way, on 10 and 4 threads
cd /Users/me/Projects/victris/accel
B=target/release/batchplay; S=data/w128x64.s1.json; L=data/w512x256.s1.json; M=models/w512x256.s1
$B live arena-21 $L ane 10 450 6 256 48 2 $M
$B live arena-21 $L ane 10 450 6 512 96 2 $M
$B live arena-21 $L ane 10 450 6 512 64 3 $M
$B live arena-21 $L ane 10 450 6 1024 128 3 $M
$B live arena-21 $S ane 10 450 6 512 96 2 models/w128x64.s1
$B live arena-21 $S today 4 450 6
$B live arena-21 $L today 4 450 6
$B live arena-21 $L ane 4 450 6 256 48 2 $M
$B live arena-21 $L ane 4 450 6 512 96 2 $M
$B live arena-21 $L ane 4 450 6 1024 128 3 $M
