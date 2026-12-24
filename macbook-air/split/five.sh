#!/bin/zsh
cd /Users/me/Projects/victris/split/mini/split-speed
./split time columns-21 w512x256.json models/columns-21 450 8 'g,512,128,2,1*5' 'a,512,128,2,1*5' 'g,512,128,2,1*3+a,512,128,2,1*2' 'b,512,128,2,1*5'
