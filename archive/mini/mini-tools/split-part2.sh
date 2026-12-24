#!/bin/zsh
cd /private/tmp/claude-501/s/780094771699/scratchpad/split/split-speed; setopt NO_BG_NICE
N=w512x256.json; M=models/columns-21
{
uptime; date -u +%H:%M:%SZ
echo "== five searches at once"
./split time columns-21 $N $M 450 8 'g,512,128,2,1*5' 'a,512,128,2,1*5' 'g,512,128,2,1*4+a,512,128,2,1*1' 'g,512,128,2,1*3+a,512,128,2,1*2' 'g,512,128,2,1*2+a,512,128,2,1*3' 'b,512,128,2,1*5' 'g,1024,256,2,1*5' 'g,1024,256,2,1*3+a,1024,256,2,1*2'
uptime; date -u +%H:%M:%SZ
} > result-part2.txt 2>&1
