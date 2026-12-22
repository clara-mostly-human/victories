// ---------------------------------------------------------------- last ticks in the same trip
//
// What `play_lines` did not find of the last ticks is worked out right after it: each different
// one once, with the lists of turns the GPU has (`sides`), by the `last_*` kernels, and goes
// into the shared table and into every cell that waits for it. The CPU gets what is left: a
// last tick with a list the GPU does not have yet, or in which neither side has a sure turn.

struct Trip {
    atomic_uint n_miss, n_play;
    uint g_play[3];
    atomic_uint n_ones, n_ends, n_any, n_first;
    uint g_miss[3], g_ones[3], g_ends[3], g_first[3];
    uint cap_miss, cap_ends, cap_any, cap_first, side_mask, same_mask;
    atomic_uint n_mixed;
    uint g_mixed[3];
    atomic_uint n_need;
    uint g_need[3], g_need_bodies[3];
    uint cap_need, need_mask;
    atomic_uint n_hard;
    uint g_any[3], g_hard[3], listed;
    // (what `duo.metal` counts in a round)
    atomic_uint n_cells, n_lines, n_base, n_slots, n_ready;
    uint cap_cells;
    uint g_lay[3], g_lines[3], g_base[3], g_cells[3], g_slots[3], g_ready[3];
    atomic_uint n_parts;
    uint cap_parts, g_parts[3];
    uint g_solve[3];
    atomic_uint n_big;
    uint g_big[3], cap_ready;
    // (where the room for cells and the free pages ran out: what is asked for after that waits)
    atomic_uint end_cells, n_pages, end_pages;
    // (last ticks with many turns in play)
    atomic_uint n_wide;
    uint g_wide[3];
    // (ways to stand that are not there yet)
    atomic_uint n_stands;
    uint g_stands[3];
};
static_assert(__builtin_offsetof(Trip, g_wide) == 356, "`LastGpu::chain` tells the GPU to look there");
static_assert(__builtin_offsetof(Trip, g_stands) == 372 && sizeof(Trip) == 384, "and there");
struct GSide {
    ulong key;   // (with the other two mixed in, so that one half written is none)
    ulong a, b;  // bodies | their number << 32, turns | their number << 32
    ulong pad;
};
constant uint F_NO_LIST = 1u << 20, F_NO_ROOM = 1u << 21, F_MANY = 1u << 12;
constant ushort M_OPEN = 0, M_SURE = 1, M_MIXED = 2, M_BACK = 3, M_DONE = 4;

inline void groups(device uint* g, uint n) {
    g[0] = (n + 31) / 32;
    g[1] = 1;
    g[2] = 1;
}

kernel void miss_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_miss, min(atomic_load_explicit(&n.n_miss, memory_order_relaxed), n.cap_miss));
    atomic_store_explicit(&n.n_wide, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_stands, 0, memory_order_relaxed);
}

// Each different last tick once: the first miss to get to the table stands for it.
kernel void ones_same(device const GNode* nodes [[buffer(16)]],
                      device const GLine* lines [[buffer(18)]],
                      device const uint* cell_line [[buffer(19)]],
                      device uint* game_miss [[buffer(22)]],
                      device atomic_uint* same [[buffer(24)]],
                      device Trip& n [[buffer(26)]],
                      device GMiss* misses [[buffer(27)]],
                      uint gid [[thread_position_in_grid]]) {
    if (gid >= min(atomic_load_explicit(&n.n_miss, memory_order_relaxed), n.cap_miss)) return;
    ulong a = misses[gid].k[0], b = misses[gid].k[1];
    misses[gid].rep = gid;
    misses[gid].what = M_OPEN;
    // (of a longer game it stays: which picture its key is of)
    if ((nodes[lines[cell_line[misses[gid].cell]].node].world_x >> 9) != 1) return;
    misses[gid].val = 0;
    uint at = (uint)(b >> 32);
    while (true) {
        device atomic_uint& s = same[at & n.same_mask];
        uint was = atomic_load_explicit(&s, memory_order_relaxed);
        if (was == 0) {
            if (atomic_compare_exchange_weak_explicit(&s, &was, gid + 1, memory_order_relaxed, memory_order_relaxed)) {
                game_miss[atomic_fetch_add_explicit(&n.n_ones, 1, memory_order_relaxed)] = gid;
                return;
            }
            if (was == 0) continue;
        }
        if (misses[was - 1].k[0] == a && misses[was - 1].k[1] == b) {
            misses[gid].rep = was - 1;
            return;
        }
        at++;
    }
}

kernel void ones_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    uint k = atomic_load_explicit(&n.n_ones, memory_order_relaxed);
    groups(n.g_ones, k);
    // (and a group for each)
    n.g_first[0] = k;
    n.g_first[1] = 1;
    n.g_first[2] = 1;
}

inline bool side_find(device const GSide* sides, uint mask, ulong key, thread uint4& l) {
    ulong h = key * 0x9E3779B97F4A7C15UL;
    uint at = (uint)(h >> 40);
    for (int k = 0; k < 64; k++, at++) {
        device const GSide& s = sides[at & mask];
        ulong a = s.a, b = s.b, w = s.key;
        if ((a | b | w) == 0) return false;
        if ((w ^ a ^ rotl(b, 29)) == key) {
            l = uint4((uint)a, (uint)(a >> 32), (uint)b, (uint)(b >> 32));
            return true;
        }
    }
    return false;
}

