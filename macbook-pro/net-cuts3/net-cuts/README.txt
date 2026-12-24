What small batches cost the network's layers, and whole searches with the release's way and the new one (third package).
  ./build.sh                       (a Mac with Metal 4 and Rust; needs no network connection)
  ./run.sh NETS_FOLDER > net-cuts3-MACHINE.txt        about 3 minutes; "./run.sh NETS_FOLDER short" about 1.5
The GPU should be otherwise idle. What goes wrong is in err.txt.
"alone": the release's first layer, each view by itself; AT_ONCE: rows of weights it reads at a time. FEW1, FEW2, FEW3: up to so
many new positions a batch, layers 1, 2 and 3 are cut up for a small batch (layer 1 as "alone"; 2 and 3: eight SIMD groups a tile).
The other ways share the 64 most frequent inputs among 16 views.
