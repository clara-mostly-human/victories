#!/bin/zsh
# About a minute and a half, beside the live bots: one search's batches on the GPU, the Neural Engine and both.
# 512x256 columns network, 450 ms a move. Touches nothing outside this folder. Output in result.txt as well.
cd "$(dirname "$0")"; setopt NO_BG_NICE
N=w512x256.json; M=models/columns-21
{
sw_vers -productVersion; sysctl -n machdep.cpu.brand_string; uptime
echo "== the chips alone, no search"; ./split raw $N $M
echo "== answers"; ./split same columns-21 $N $M 8 5000
echo "== one search (chip, lines under way, batch, batches out a chip, search cores)"
./split time columns-21 $N $M 450 8 g,512,128,2,1 a,512,128,2,1 b,512,128,2,1 b,512,64,2,1 g,1024,256,2,1 a,1024,256,2,1 b,1024,256,2,1 b,1024,128,2,1 g,512,128,2,2 b,512,128,2,2 b,1024,128,2,2
echo "== five searches at once"
./split time columns-21 $N $M 450 8 'g,512,128,2,1*5' 'a,512,128,2,1*5' 'g,512,128,2,1*4+a,512,128,2,1*1' 'g,512,128,2,1*3+a,512,128,2,1*2' 'g,512,128,2,1*2+a,512,128,2,1*3' 'b,512,128,2,1*5' 'g,1024,256,2,1*5' 'g,1024,256,2,1*3+a,1024,256,2,1*2'
uptime
} 2>&1 | tee result.txt
