#!/bin/sh
# reads the kernels with clang's OpenCL C++ (types and address spaces; not Metal's own functions): check/check.sh FILE...
cd "$(dirname "$0")/.."
(cat check/msl.h; echo "#define H1 512"; echo "#define H2 256"; echo "#define OUT 72"; echo "#define NV 4096"; echo "#define ROWS 3206"; cat src/gs.h src/tree.h src/flow.h; sed -n '/^#define ACT/,/^#define WORLD/p' src/net.metal; cat src/lists.metal; cat "$@") | sed "s/^    threadgroup float pool.TURNS_MAX.;/    threadgroup float* pool = 0;/" > /tmp/all.clcpp
clang -x clcpp -cl-std=clc++2021 -Xclang -finclude-default-header -fsyntax-only -target spir64-unknown-unknown -Wno-unknown-attributes -Wno-ignored-attributes /tmp/all.clcpp
