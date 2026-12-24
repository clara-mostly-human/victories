How long the GPU works on the network's three layers, for different ways of cutting up the work (second package).
  ./build.sh                       (a Mac with Metal 4 and Rust; needs no network connection)
  ./run.sh NETS_FOLDER > net-cuts2-MACHINE.txt        about 3 minutes; "./run.sh NETS_FOLDER short" a bit over 1
The GPU should be otherwise idle. What goes wrong is in err.txt.
"alone": the first layer as in e99f1b0e6, each view by itself; AT_ONCE: rows of weights it reads at a time.
The others share the HOT most frequent inputs among 16 views, with SIMDS SIMD groups a group; SUM_IS_HALF: sums in half floats.
TWO_K, THREE_K: so many SIMD groups add up a tile of layers 2 and 3 together.
