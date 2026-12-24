#!/bin/zsh
cd /Users/me/Projects/victris/accel
target/release/batchplay livecmp arena-21 data/w128x64.s1.json data/w512x256.s1.json models/w128x64.s1 models/w512x256.s1 300 8 \
 s,today,10,plain s,today,10,fast s,today,4,plain s,today,4,fast b,today,10,fast b,today,4,fast \
 b,ane,10,plain,512,96,2 b,ane,10,fast,512,96,2 b,ane,4,plain,256,48,2 b,ane,4,fast,256,48,2 b,ane,4,fast,512,96,2 b,ane,6,fast,512,96,2 b,ane,6,fast,1024,128,3 b,gpu,6,fast,512,96,2
