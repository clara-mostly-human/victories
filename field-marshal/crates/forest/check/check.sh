#!/bin/sh
# Reads the kernels with clang's OpenCL C++, where there is no Metal: types and address spaces, not Metal's own functions nor the two
# layers that use its tensors. And shim.m, by the parts of Apple's headers it uses.
cd "$(dirname "$0")/.." || exit 1
theirs=../gpusearch
all=$(mktemp -d)/all.clcpp
{
    cat $theirs/check/msl.h
    printf '#define H1 512\n#define H2 256\n#define OUT 72\n#define NETS 8\n#define NV 16384\n#define ROWS 3206\n#define TILE 16\n'
    cat $theirs/src/gs.h
    sed -n '/^#define ACT/,/^#define PLACE/p' $theirs/src/net.metal
    cat src/tree.h $theirs/src/lists.metal src/lanes.h src/forest.h src/forest.metal
} | sed 's/^#define ACT(z).*/#define ACT(z) ((z) \/ (1.0f + fabs(z)))/; s/^    threadgroup uint codes.TURNS_MAX.;/    threadgroup uint* codes = 0;/; s/^    threadgroup float4 pool.TURNS_MAX . 4.;/    threadgroup float4* pool = 0;/' > "$all"
clang -x clcpp -cl-std=clc++2021 -Xclang -finclude-default-header -fsyntax-only -target spir64-unknown-unknown -Wno-unknown-attributes -Wno-ignored-attributes "$all" && echo "the kernels read without a fault"
clang -x objective-c -fblocks -fobjc-arc -fobjc-runtime=macosx-15.0 -fsyntax-only -Wall -I$theirs/check/apple src/shim.m && echo "shim.m read without a fault"
