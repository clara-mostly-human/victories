#!/bin/zsh
# About a minute: lines a second of one live search on the GPU, 1 thread, 450 ms a move, with the 512x256 and the
# 1024x512 columns network in turn, twice. Run it while the live bots play: that is the speed they would get.
cd "$(dirname "$0")"
sysctl -n machdep.cpu.brand_string; uptime
for i in 1 2; do for n in 512x256 1024x512; do echo "$n"; ./speed columns-21 w$n.json 450 6 512:0 1024:0 256:0; done; done
