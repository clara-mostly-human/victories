// Each game's place in the arrays the `last_*` kernels work in: its pairs of bodies first.
kernel void ones_make(device GGame* games [[buffer(7)]],
                      device uint* pair_game [[buffer(10)]],
                      device const uint* need_of [[buffer(11)]],
                      device const GNeed* needs [[buffer(12)]],
                      device GBounds* bounds [[buffer(14)]],
                      device const uint* asked [[buffer(15)]],
                      device uint* body_game [[buffer(17)]],
                      device const GNode* nodes [[buffer(16)]],
                      device const GLine* lines [[buffer(18)]],
                      device const uint* cell_line [[buffer(19)]],
                      device const uint* game_miss [[buffer(22)]],
                      device const GSide* sides [[buffer(23)]],
                      device Trip& n [[buffer(26)]],
                      device const GMiss* misses [[buffer(27)]],
                      uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&n.n_ones, memory_order_relaxed)) return;
    uint m = game_miss[gid];
    atomic_store_explicit(&bounds[gid].floor, (int)0x80000000, memory_order_relaxed);
    atomic_store_explicit(&bounds[gid].ceiling, 0x7FFFFFFF, memory_order_relaxed);
    atomic_store_explicit(&bounds[gid].flags, 0, memory_order_relaxed);
    GGame q;
    q.world_x = nodes[lines[cell_line[misses[m].cell]].node].world_x & 511;
    q.state = m;
    for (uint z = 0; z < 2; z++) {
        ulong key = side_of(nodes, lines, cell_line, misses[m], z);
        uint4 l = uint4(0);
        if (!side_find(sides, n.side_mask, key, l)) {
            // (being made in this trip)
            uint at = (uint)((key * 0x9E3779B97F4A7C15UL) >> 36);
            for (;; at++) {
                uint was = asked[at & n.need_mask];
                if (was == 0) break;
                if (side_of(nodes, lines, cell_line, misses[game_miss[(was - 1) >> 1]], (was - 1) & 1) != key) continue;
                uint i = need_of[was - 1];
                if (i < n.cap_need) l = uint4(needs[i].bodies, needs[i].nb, 0, 0);
                break;
            }
        }
        if (l.y == 0) {
            atomic_store_explicit(&bounds[gid].flags, F_NO_ROOM, memory_order_relaxed);
            return;
        }
        q.bodies[z] = l.x;
        q.nb[z] = l.y;
    }
    uint ne = q.nb[0] * q.nb[1], na = q.nb[0] + q.nb[1];
    uint e = atomic_fetch_add_explicit(&n.n_ends, ne, memory_order_relaxed);
    uint a = atomic_fetch_add_explicit(&n.n_any, na, memory_order_relaxed);
    q.ends = e;
    q.any = a;
    if (e + ne > n.cap_ends || a + na > n.cap_any) {
        for (uint i = e; i < e + ne && i < n.cap_ends; i++) pair_game[i] = 0xFFFFFFFF;
        for (uint i = a; i < a + na && i < n.cap_any; i++) body_game[i] = 0xFFFFFFFF;
        atomic_store_explicit(&bounds[gid].flags, F_NO_ROOM, memory_order_relaxed);
        return;
    }
    games[gid] = q;
    for (uint i = 0; i < ne; i++) pair_game[e + i] = gid;
    for (uint i = 0; i < na; i++) body_game[a + i] = gid | (i < q.nb[0] ? 0 : 0x80000000);
}

kernel void ends_groups(device uint* pair_game [[buffer(10)]],
                        device uint* body_game [[buffer(17)]],
                        device Trip& n [[buffer(26)]],
                        uint gid [[thread_position_in_grid]]) {
    uint e = min(atomic_load_explicit(&n.n_ends, memory_order_relaxed), n.cap_ends);
    groups(n.g_ends, e);
    // (there is room for one group more)
    for (uint i = e; (i & 31) != 0; i++) pair_game[i] = 0xFFFFFFFF;
    uint a = min(atomic_load_explicit(&n.n_any, memory_order_relaxed), n.cap_any);
    groups(n.g_any, a);
    for (uint i = a; (i & 31) != 0; i++) body_game[i] = 0xFFFFFFFF;
}

kernel void hard_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_hard, atomic_load_explicit(&n.n_hard, memory_order_relaxed));
}

// Then its turns.
kernel void ones_turns(device GGame* games [[buffer(7)]],
                       device uint* any [[buffer(13)]],
                       device GBounds* bounds [[buffer(14)]],
                       device uint* turn_game [[buffer(15)]],
                       device const GNode* nodes [[buffer(16)]],
                       device const GLine* lines [[buffer(18)]],
                       device const uint* cell_line [[buffer(19)]],
                       device const GSide* sides [[buffer(23)]],
                       device Trip& n [[buffer(26)]],
                       device const GMiss* misses [[buffer(27)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&n.n_ones, memory_order_relaxed)) return;
    if (atomic_load_explicit(&bounds[gid].flags, memory_order_relaxed) != 0) return;
    device GGame& q = games[gid];
    uint nt[2];
    for (uint z = 0; z < 2; z++) {
        uint4 l;
        if (!side_find(sides, n.side_mask, side_of(nodes, lines, cell_line, misses[q.state], z), l)) {
            atomic_store_explicit(&bounds[gid].flags, F_NO_LIST, memory_order_relaxed);
            return;
        }
        if (l.w == 0) {
            atomic_store_explicit(&bounds[gid].flags, F_MANY, memory_order_relaxed);
            return;
        }
        // (the same bodies in the same order, wherever they are)
        q.bodies[z] = l.x;
        q.turns[z] = l.z;
        nt[z] = l.w;
    }
    uint all = nt[0] + nt[1], f = atomic_fetch_add_explicit(&n.n_first, all, memory_order_relaxed);
    if (f + all > n.cap_first) {
        for (uint i = f; i < f + all && i < n.cap_first; i++) turn_game[i] = 0xFFFFFFFF;
        atomic_store_explicit(&bounds[gid].flags, F_NO_ROOM, memory_order_relaxed);
        return;
    }
    q.first[0] = f;
    q.first[1] = f + nt[0];
    q.nt1 = nt[1];
    for (uint i = 0; i < 2 * (q.nb[0] + q.nb[1]); i++) any[2 * q.any + i] = 0;
    for (uint i = 0; i < nt[0]; i++) turn_game[f + i] = gid;
    for (uint i = nt[0]; i < all; i++) turn_game[f + i] = gid | 0x80000000;
}

kernel void turns_groups(device uint* turn_game [[buffer(15)]],
                         device Trip& n [[buffer(26)]],
                         uint gid [[thread_position_in_grid]]) {
    uint f = min(atomic_load_explicit(&n.n_first, memory_order_relaxed), n.cap_first);
    groups(n.g_first, f);
    for (uint i = f; (i & 31) != 0; i++) turn_game[i] = 0xFFFFFFFF;
}

// A small whole number as the bits of an f64.
inline ulong bits_of(int v) {
    if (v == 0) return 0;
    ulong m = (ulong)(uint)iabs_(v);
    int up = 63 - (int)clz(m);
    return (v < 0 ? 1UL << 63 : 0) | (ulong)(1023 + up) << 52 | ((m << (52 - up)) & 0xFFFFFFFFFFFFFUL);
}

inline void table_put(device ulong4* table, uint mask, ulong a, ulong b, ulong v, int lo, int hi) {
    ulong l = (ulong)(uint)lo << 32 | (ulong)(uint)hi;
    table[a & (ulong)mask] = ulong4(a ^ v, b ^ rotl(l, 17) ^ v, v, l);
}

kernel void ones_put(device GBounds* bounds [[buffer(14)]],
                     device uint* game_miss [[buffer(22)]],
                     device ulong4* last_table [[buffer(25)]],
                     device Trip& n [[buffer(26)]],
                     device GMiss* misses [[buffer(27)]],
                     device const uint* lim [[buffer(17)]],
                     uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&n.n_ones, memory_order_relaxed)) return;
    device GMiss& r = misses[game_miss[gid]];
    int lo = atomic_load_explicit(&bounds[gid].floor, memory_order_relaxed), hi = atomic_load_explicit(&bounds[gid].ceiling, memory_order_relaxed);
    uint why = atomic_load_explicit(&bounds[gid].flags, memory_order_relaxed);
    if (why != 0) {
        r.what = M_BACK;
        // (why: bit 13 no list, 14 no room, else the flags of `step`)
        r.val = (short)((why & 0x1FFF) | why >> 7);
    } else if (lo != hi) {
        r.what = M_MIXED;
        game_miss[n.cap_miss + atomic_fetch_add_explicit(&n.n_mixed, 1, memory_order_relaxed)] = gid;
    } else {
        int v = lo - r.here;
        r.what = M_SURE;
        r.val = (short)v;
        table_put(last_table, lim[0], r.k[0], r.k[1], bits_of(v), v, -v);
        if (r.o[0] != 0) table_put(last_table, lim[0], r.o[0], r.o[1], bits_of(-v), -v, v);
    }
}

kernel void cells_fill(device GCell* outs [[buffer(20)]],
                       device Trip& n [[buffer(26)]],
                       device const GMiss* misses [[buffer(27)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid >= min(atomic_load_explicit(&n.n_miss, memory_order_relaxed), n.cap_miss)) return;
    uint rep = misses[gid].rep;
    device GCell& o = outs[misses[gid].cell];
    if (misses[rep].what == M_SURE) {
        o.v = (ulong)(long)misses[rep].val;
        o.what = C_EVEN;
    } else if (misses[rep].what == M_DONE) {
        o.v = misses[rep].side[0];
        o.what = C_HIT;
    } else if (misses[rep].what == M_BACK && (misses[rep].val & 0x6000) != 0) {
        // (asked again: by then most of the others are in the table)
        o.what = C_FULL;
    } else {
        o.v = rep;
    }
}
