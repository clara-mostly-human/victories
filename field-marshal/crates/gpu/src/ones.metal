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

// One of last ticks, with its floors and the tiles each side's answer rests on (`Cache::get`).
inline void last_put(device ulong4* table, uint mask, ulong a, ulong b, ulong v, int lo, int hi, uint2 on) {
    #define SHORT7(f) ((ulong)(uint)(iabs_(f) < 64 ? (f) : -64) & 127)
    ulong l = SHORT7(lo) << 7 | SHORT7(hi) | (ulong)on.x << 14 | (ulong)on.y << 39;
    table[a & (ulong)mask] = ulong4(a ^ v, b ^ rotl(l, 17) ^ v, v, l);
}

// The tiles body `b` of side `z` is on against each body of the other side, as `tiles_put` has them.
// `most`: what the other side gets at most; `hurt`: what one more shot of it takes.
inline uint tiles_of(device const GGame& q, device const GBody* bodies, device const GEnd* ends, uint z, uint b, int2 from, int most, thread const int* hurt) {
    if (bodies[q.bodies[z] + b].dash) return 0;
    uint m = 0, n = q.nb[1 - z];
    for (uint a = 0; a < n; a++) {
        device const GEnd& end = ends[q.ends + (z == 0 ? b * q.nb[1] + a : a * q.nb[1] + b)];
        // (where that is so bad for the other that a hit more does not make up for it, it does not matter)
        int own = imax_(end.hp[1 - z], 0) - imax_(end.hp[z], 0);
        if (own + hurt[(end.powered >> (1 - z)) & 1] <= most) continue;
        uint k = tiles_put((int)end.at[2 * z] - from.x, (int)end.at[2 * z + 1] - from.y);
        if (k == TILES_ALL) return TILES_ALL;
        m |= k;
    }
    return m;
}

kernel void ones_put(constant GRules* worlds [[buffer(0)]],
                     device const GState* states [[buffer(4)]],
                     device const GGame* games [[buffer(7)]],
                     device const GBody* bodies [[buffer(8)]],
                     device const GTurn* turns [[buffer(9)]],
                     device const GEnd* ends [[buffer(11)]],
                     device const int* worst [[buffer(15)]],
                     device GBounds* bounds [[buffer(14)]],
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
        uint2 on = uint2(r.o[0] == 0 ? TILES_ALL : TILES_ASK);
        if (r.o[0] == 0) {
            // of the turns that hold the other to it, the one that is on the fewest tiles
            device const GGame& q = games[gid];
            constant GRules& R = worlds[q.world_x & 127];
            uint x = (q.world_x >> 8) & 1;
            int hurt[2] = {0, 0};
            if (R.gun >= 0) {
                hurt[0] = R.hits * shot_damage(R, R.gun, false);
                hurt[1] = R.hits * shot_damage(R, R.gun, true);
            }
            int pic = (int)(r.o[1] >> 60) & 7;
            for (uint z = 0; z < 2; z++) {
                device const GFighter& f = states[q.state].f[z == 0 ? x : 1 - x];
                int want = z == 0 ? lo : -lo;
                uint nt = z == 0 ? q.first[1] - q.first[0] : q.nt1, had = 0xFFFFFFFF, best = 33, tried = 0;
                for (uint i = 0; i < nt && best > 1 && tried < 6; i++) {
                    if (worst[q.first[z] + i] != want) continue;
                    uint b = turns[q.turns[z] + i].body;
                    if (b == had) continue;
                    had = b;
                    tried++;
                    uint m = tiles_of(q, bodies, ends, z, b, int2(f.px, f.py), -want, hurt);
                    if (popcount(m) >= best) continue;
                    best = popcount(m);
                    on[z] = m;
                }
                on[z] = tiles_turned(on[z], pic, false);
            }
            r.o[1] = (r.o[1] & 0xF000000000000000UL) | (ulong)on.x | (ulong)on.y << 25;
        }
        last_put(last_table, lim[0], r.k[0], r.k[1], bits_of(v), v, -v, on);
        if (r.o[0] != 0) last_put(last_table, lim[0], r.o[0], r.o[1], bits_of(-v), -v, v, on);
    }
}

kernel void cells_fill(device GCell* outs [[buffer(20)]],
                       device Trip& n [[buffer(26)]],
                       device const GMiss* misses [[buffer(27)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid >= min(atomic_load_explicit(&n.n_miss, memory_order_relaxed), n.cap_miss)) return;
    uint rep = misses[gid].rep;
    device GCell& o = outs[misses[gid].cell];
    if (misses[gid].o[0] == 0 && (misses[rep].what == M_SURE || misses[rep].what == M_DONE)) {
        // (`play_lines`: the tiles were not known then)
        ulong mine = misses[gid].o[1], all = misses[rep].o[1];
        uint on = tiles_turned((uint)((mine >> 63) != 0 ? all >> 25 : all) & TILES_ALL, (int)(mine >> 60) & 7, true);
        uint was = ((uint)(ushort)o.floor[0] | (uint)(ushort)o.floor[1] << 16) & ~TILES_ALL;
        o.floor[0] = (short)(ushort)(was | on);
        o.floor[1] = (short)(ushort)((was | on) >> 16);
    }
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
