#!/bin/zsh
# what the mini will do: the three programs from the clean clone with both patches on, by the plain build line; then the crate's own tests
cd /Users/me/Projects/victris/split/gpu-new/try/field-marshal; export PATH=$HOME/.cargo/bin:$PATH
cargo build --release --offline -p victris-gpusearch --example engine --example beside 2>&1 | tail -2
cp target/release/examples/engine target/release/examples/beside ../../../pack/neural-engine-beside/
echo BUILT
cargo test --release --offline -p victris-gpusearch 2>&1 | grep -E "^test |test result|panicked|^error"
echo DONE
