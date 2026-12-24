How long the GPU works on the network's three layers, for different ways of cutting up the work.
  ./build.sh                       (a Mac with Metal 4 and Rust; needs no network connection)
  ./run.sh NETS_FOLDER > net-cuts-MACHINE.txt        about 4 minutes; "./run.sh NETS_FOLDER short" about 1
The GPU should be otherwise idle. What goes wrong is in err.txt.
"release" is the first layer as in b1572af23. HOT: inputs that go through one matrix product; SIMDS: SIMD groups of a group in
layer 1; TWO_R x TWO_C, THREE_R x 3: tiles a group in layers 2 and 3; FIXED: sizes known to the compiler; SUM_IS_HALF: sums in
half floats.
