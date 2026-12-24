#!/bin/zsh
export PATH=$HOME/.cargo/bin:$PATH
cd /Users/me/Projects/victris/victories/field-marshal
cargo build --release --locked -p victris-engine --bin azgen --bin aztrain --bin pvbench --target-dir /Users/me/Projects/victris/accel/target
