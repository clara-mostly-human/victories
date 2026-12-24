#!/bin/zsh
export PATH=$HOME/.cargo/bin:$PATH
cd /Users/me/Projects/victris/accel/netbench
cargo build --release --target-dir /Users/me/Projects/victris/accel/target
