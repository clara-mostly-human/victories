// The search's own functions for the processor: `gs.h` and the tree as C++.
#pragma once
#ifdef __APPLE__
typedef unsigned long ulong;  // (macOS has uint and ushort but not this one)
#endif
// (all of the library's headers before gs.h, which gives `thread` and `constant` a meaning of their own)
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <tuple>
#include <utility>
#include <vector>
#ifdef __ARM_NEON
#include <arm_neon.h>
#endif
#include "gs.h"
#define OUT 72
#include "tree.h"
#include "flow.h"
typedef _Float16 half;
// The shares of a list's first turns, for its answer.
static inline void first_of(const GAct* list, uint len, ushort* first) {
    for (uint k = 0; k < FIRST_TURNS; k++) {
        const half p = (half)(k < len ? std::max(list[k].prior, NO_TURN) : NO_TURN);
        memcpy(first + k, &p, sizeof p);
    }
}
struct Tables {
    const GRules* R;
    const uchar* walls;
    const uint* free;
    const uchar* los;
    const ulong* near7;
    const GSweep* sweeps;
    const GDir* dirs;
    const schar* reach;
    const schar* bounce;
    int sums;
};
static_assert(offsetof(GPos, s) == 4 * W_SHOTS && offsetof(GPos, a) == 4 * W_AREAS && sizeof(GPos) % 4 == 0, "a position's words");
static World world(const Tables* t) { return World{t->R, t->walls, t->free, t->los, t->near7, t->sweeps, t->dirs, t->reach, t->bounce, t->sums != 0}; }
