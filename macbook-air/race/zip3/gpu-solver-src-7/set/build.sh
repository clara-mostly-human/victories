#!/bin/zsh
# builds the solver (Rust, Xcode's command line tools); no built program is in this folder
cd ${0:A:h}/../field-marshal && nice cargo build --release -p marshal --features gpu --bin grow3 --target-dir target-gpu
