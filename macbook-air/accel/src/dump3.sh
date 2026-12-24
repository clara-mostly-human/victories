#!/bin/zsh
cd /Users/me/Projects/victris/accel
target/release/netbench dump arena-21 data/deep.az data/deepm.bin mirror && target/release/netbench dump arena-21 data/test.az data/test128.bin
