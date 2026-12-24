#!/bin/zsh
export PATH=$HOME/.cargo/bin:$PATH
cd /Users/me/Projects/victris/accel/repo/field-marshal
cargo build --release --locked -p marshal --bin grow3 --target-dir /Users/me/Projects/victris/accel/target
