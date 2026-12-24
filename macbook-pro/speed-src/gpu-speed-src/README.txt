speed: lines a second of one learned search that reads its positions on the GPU in batches,
fed by one processor core. Source as of the third GPU change (commit 4d6188a on r60 560bb83).

Needs macOS 26 (the GPU code uses Metal 4) and Rust. Build and run:

  cargo build --release -p victris-gpunet --example speed
  target/release/examples/speed columns-21 nets/w512x256.json 450 6 128:0 256:0 512:0 1024:0

Arguments: map, network, think time in ms, positions, then LINES_UNDER_WAY:LOSS for each setting
(loss 0 is what the live scout uses). Each setting runs on every position, one after another.
