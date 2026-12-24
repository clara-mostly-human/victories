#!/bin/zsh
# About two minutes, beside the live bots: one search on the GPU fed by one, two and three processor cores.
# 512x256 columns network, 450 ms a move. Touches nothing outside this folder. Output in result.txt as well.
cd "$(dirname "$0")"; setopt NO_BG_NICE
N=w512x256.json
{
sw_vers -productVersion; sysctl -n machdep.cpu.brand_string; uptime
for round in 1 2; do
echo "== round $round. chip, lines under way, batch, batches out, cores"
echo "one core, the code before"; ./before time columns-21 $N none 450 8 g,512,128,2,1 g,1024,256,2,1
echo "the code now"; ./now time columns-21 $N none 450 8 g,512,128,2,1 g,1024,256,2,1 g,512,128,2,2 g,1024,256,2,2 g,512,128,2,3 g,1024,256,2,3
done
echo "== several searches at once"
./now time columns-21 $N none 450 8 'g,1024,256,2,1*5' 'g,1024,256,2,2*5' 'g,1024,256,2,1*3' 'g,1024,256,2,2*3' 'g,1024,256,2,3*2'
uptime
} 2>&1 | tee result.txt
