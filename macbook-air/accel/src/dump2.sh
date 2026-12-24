#!/bin/zsh
cd /Users/me/Projects/victris/accel
target/release/netbench dump arena-21 data/train2.az data/train2m.bin mirror; ls -la data/train2m.bin
