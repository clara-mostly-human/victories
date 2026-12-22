#!/bin/sh
# Reads the kernels with clang's OpenCL C++, where there is no Metal: types and address spaces, not
# Metal's own functions nor the two layers that use its tensors.
cd "$(dirname "$0")/.." || exit 1
all=$(mktemp -d)/all.clcpp
{
    cat check/msl.h
    printf '#define H1 512\n#define H2 256\n#define OUT 72\n#define NV 4096\n#define ROWS 3206\n#define KNOWN 1024\n#define SALT 0\n#define TILE 16\n#define NAMES 1\n#define SIDE 1\n'
    cat src/gs.h
    sed -n '/^#define ACT/,/^#define PLACE/p' src/net.metal
    cat src/tree.h src/lists.metal src/flow.h src/flow.metal src/ane.metal
} | sed "s/^    threadgroup uint codes.TURNS_MAX.;/    threadgroup uint* codes = 0;/; s/^    threadgroup float4 pool.TURNS_MAX . 4.;/    threadgroup float4* pool = 0;/" > "$all"
clang -x clcpp -cl-std=clc++2021 -Xclang -finclude-default-header -fsyntax-only -target spir64-unknown-unknown -Wno-unknown-attributes -Wno-ignored-attributes "$all" && echo "kernels read without a fault"
# shim.m, by the parts of Apple's headers it uses
clang -x objective-c -fobjc-arc -fobjc-runtime=macosx-15.0 -fblocks -fsyntax-only -Wall -Icheck/apple src/shim.m && echo "shim.m read without a fault"
