#!/bin/sh
# Reads the kernels with clang's OpenCL C++, where there is no Metal: types and address spaces, not
# Metal's own functions nor the two layers that use its tensors.
cd "$(dirname "$0")/.." || exit 1
all=$(mktemp -d)/all.clcpp
read_as() {
    sed "s/^    threadgroup uint codes.TURNS_MAX.;/    threadgroup uint* codes = 0;/; s/^    threadgroup float4 pool.TURNS_MAX . 4.;/    threadgroup float4* pool = 0;/" > "$all"
    clang -x clcpp -cl-std=clc++2021 -Xclang -finclude-default-header -fsyntax-only -target spir64-unknown-unknown -Wno-unknown-attributes -Wno-ignored-attributes "$all" && echo "$1 read without a fault"
}
start() {
    cat check/msl.h
    printf '#define H1 512\n#define H2 256\n#define OUT 72\n#define NV 4096\n#define ROWS 3206\n#define KNOWN 1024\n#define SALT 0\n#define TILE 16\n#define NAMES 1\n#define SIDE 1\n#define VIEWS 512\n#define NINE_EACH 4\n#define WAVE_BITS 13\n'
    cat src/gs.h
    sed -n '/^#define ACT/,/^#define PLACE/p' src/net.metal
    cat src/tree.h src/lists.metal
}
{ start; cat src/flow.h src/flow.metal; } | read_as "kernels"
{ start; cat src/sea.metal src/lanes.h src/wave.h src/wave.metal; } | sed 's/packed_half4(half4(\(.*\)));$/fake_half4(\1);/' | read_as "kernels of the waves"
# shim.m, by the parts of Apple's headers it uses
clang -x objective-c -fblocks -fobjc-arc -fobjc-runtime=macosx-15.0 -fsyntax-only -Wall -Icheck/apple src/shim.m && echo "shim.m read without a fault"
